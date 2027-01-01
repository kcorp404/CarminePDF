use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use windows::core::w;
use windows::core::BSTR;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Foundation::{DISP_E_BADPARAMCOUNT, DISP_E_EXCEPTION, DISP_E_MEMBERNOTFOUND, DISP_E_TYPEMISMATCH, DISP_E_UNKNOWNNAME};
use windows::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Storage::Xps::Printing::PrintDocumentPackageCompletion_Canceled;
use windows::Win32::Storage::Xps::Printing::PrintDocumentPackageCompletion_Completed;
use windows::Win32::Storage::Xps::Printing::PrintDocumentPackageCompletion_Failed;
use windows::Win32::System::Com::DISPATCH_METHOD;
use windows::Win32::System::Ole::DISPID_UNKNOWN;
use windows::Win32::System::Threading::CreateEventW;
use windows::Win32::System::Threading::SetEvent;
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::System::Variant::{VARIANT, VT_BYREF};
use windows::Win32::{
    Foundation::E_NOTIMPL,
    Storage::Xps::Printing::{IPrintDocumentPackageStatusEvent, IPrintDocumentPackageStatusEvent_Impl, PrintDocumentPackageStatus},
    System::Com::{IDispatch, IDispatch_Impl, ITypeInfo, DISPATCH_FLAGS, DISPPARAMS, EXCEPINFO},
};
use windows_implement::implement;

#[implement(IPrintDocumentPackageStatusEvent, IDispatch)]
pub struct PrintCompletionSource {
    event: HANDLE,
    // PdfCraft patch: preserve the terminal state. Upstream signaled the same
    // event for completed, canceled and failed jobs, then reported all as Ok.
    completion: Arc<AtomicU8>,
}

/// PdfCraft patch: a bounded wait that distinguishes every terminal state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum PrintCompletion {
    /// Windows reported that the print package completed.
    Completed = 1,
    /// Windows reported that the print package was canceled.
    Canceled = 2,
    /// Windows reported that the print package failed.
    Failed = 3,
    /// Windows did not report a terminal state before the deadline.
    TimedOut = 4,
    /// Waiting on the event handle itself failed.
    WaitFailed = 5,
}

// A slow printer can continue after this deadline. Callers must say so and
// must not automatically retry a timed-out job, which could print twice.
const PRINT_COMPLETION_TIMEOUT_MS: u32 = 120_000;

impl PrintCompletionSource {
    pub fn new() -> windows::core::Result<Self> {
        let event = unsafe { CreateEventW(None, true, false, None)? };
        Ok(Self { event, completion: Arc::new(AtomicU8::new(0)) })
    }
    pub fn waiter(&self) -> PrintCompletionWaiter {
        PrintCompletionWaiter { event: self.event, completion: Arc::clone(&self.completion) }
    }
}

pub struct PrintCompletionWaiter {
    event: HANDLE,
    completion: Arc<AtomicU8>,
}

impl PrintCompletionWaiter {
    pub fn wait(&self) -> PrintCompletion {
        self.wait_for(PRINT_COMPLETION_TIMEOUT_MS)
    }

    /// A short wait used when closing the package already failed. Cancellation often
    /// signals the completion event and then makes `Close` return an error.
    pub fn wait_up_to(&self, timeout_ms: u32) -> PrintCompletion {
        self.wait_for(timeout_ms)
    }

    fn wait_for(&self, timeout_ms: u32) -> PrintCompletion {
        // PdfCraft patch: never leave the application blocked forever in a
        // printer driver or spooler that does not send a completion event.
        match unsafe { WaitForSingleObject(self.event, timeout_ms) } {
            WAIT_OBJECT_0 => match self.completion.load(Ordering::Acquire) {
                1 => PrintCompletion::Completed,
                2 => PrintCompletion::Canceled,
                3 => PrintCompletion::Failed,
                _ => PrintCompletion::WaitFailed,
            },
            WAIT_TIMEOUT => PrintCompletion::TimedOut,
            _ => PrintCompletion::WaitFailed,
        }
    }
}

impl Drop for PrintCompletionSource {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}

impl IPrintDocumentPackageStatusEvent_Impl for PrintCompletionSource_Impl {
    fn PackageStatusUpdated(&self, packagestatus: *const PrintDocumentPackageStatus) -> windows::core::Result<()> {
        unsafe {
            if packagestatus.is_null() {
                return Err(windows::core::Error::from_hresult(E_INVALIDARG));
            }
            let status = &*packagestatus;
            let terminal = match status.Completion {
                #[allow(non_upper_case_globals)]
                PrintDocumentPackageCompletion_Completed => Some(PrintCompletion::Completed),
                #[allow(non_upper_case_globals)]
                PrintDocumentPackageCompletion_Canceled => Some(PrintCompletion::Canceled),
                #[allow(non_upper_case_globals)]
                PrintDocumentPackageCompletion_Failed => Some(PrintCompletion::Failed),
                _ => None,
            };
            // Edition 2021: this vendored crate cannot use let chains.
            if let Some(terminal) = terminal {
                if self.completion.compare_exchange(0, terminal as u8, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                    SetEvent(self.event)?;
                }
            }
        }
        Ok(())
    }
}

impl IDispatch_Impl for PrintCompletionSource_Impl {
    fn GetTypeInfoCount(&self) -> windows::core::Result<u32> {
        Ok(0)
    }
    fn GetTypeInfo(&self, _itinfo: u32, _lcid: u32) -> windows::core::Result<ITypeInfo> {
        Err(windows::core::Error::from_hresult(E_NOTIMPL))
    }
    fn GetIDsOfNames(
        &self,
        _riid: *const windows::core::GUID,
        rgsznames: *const windows::core::PCWSTR,
        cnames: u32,
        _lcid: u32,
        rgdispid: *mut i32,
    ) -> windows::core::Result<()> {
        let names = unsafe { std::slice::from_raw_parts(rgsznames, cnames as usize) };
        let dispid = unsafe { std::slice::from_raw_parts_mut(rgdispid, cnames as usize) };
        let mut unknown_found = false;
        for (name, dispid) in names.iter().zip(dispid.iter_mut()) {
            if *name == w!("PackageStatusUpdated") {
                *dispid = 1;
            } else {
                *dispid = DISPID_UNKNOWN;
                unknown_found = true;
            }
        }
        if unknown_found {
            Err(windows::core::Error::from_hresult(DISP_E_UNKNOWNNAME))
        } else {
            Ok(())
        }
    }
    fn Invoke(
        &self,
        dispidmember: i32,
        _riid: *const windows::core::GUID,
        _lcid: u32,
        wflags: DISPATCH_FLAGS,
        pdispparams: *const DISPPARAMS,
        pvarresult: *mut VARIANT,
        pexcepinfo: *mut EXCEPINFO,
        puargerr: *mut u32,
    ) -> windows::core::Result<()> {
        if dispidmember == 1 && wflags == DISPATCH_METHOD {
            if !pvarresult.is_null() {
                unsafe {
                    (*pvarresult) = Default::default();
                }
            }
            let params = unsafe { &*pdispparams };
            if params.cArgs != 1 {
                return Err(windows::core::Error::from_hresult(DISP_E_BADPARAMCOUNT));
            }
            let arg = unsafe { &*params.rgvarg };
            let vt = unsafe { arg.Anonymous.Anonymous.vt };
            if vt.0 & VT_BYREF.0 == 0 {
                if !puargerr.is_null() {
                    unsafe {
                        *puargerr = 0;
                    }
                }
                return Err(windows::core::Error::from_hresult(DISP_E_TYPEMISMATCH));
            }
            let status = unsafe { arg.Anonymous.Anonymous.Anonymous.byref } as *const PrintDocumentPackageStatus;
            if let Err(e) = self.PackageStatusUpdated(status) {
                if !pexcepinfo.is_null() {
                    unsafe {
                        (*pexcepinfo).wCode = 0;
                        (*pexcepinfo).bstrSource = ManuallyDrop::new(BSTR::default());
                        (*pexcepinfo).bstrDescription = ManuallyDrop::new(BSTR::default());
                        (*pexcepinfo).bstrHelpFile = ManuallyDrop::new(BSTR::default());
                        (*pexcepinfo).dwHelpContext = 0;
                        (*pexcepinfo).scode = e.code().0;
                    }
                }
                Err(windows::core::Error::from_hresult(DISP_E_EXCEPTION))
            } else {
                Ok(())
            }
        } else {
            Err(windows::core::Error::from_hresult(DISP_E_MEMBERNOTFOUND))
        }
    }
}
