use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::NonNull;

use tokio::sync::oneshot;

pub(crate) type Reply = (i32, Option<String>);

type Callback = extern "C" fn(*mut c_void, i32, *const c_char);

unsafe extern "C" {
    fn hk_ai_availability() -> i32;
    fn hk_ai_prewarm();
    fn hk_ai_generate(
        instructions: *const c_char,
        input: *const c_char,
        schema: *const c_char,
        callback: Callback,
        context: *mut c_void,
    ) -> *mut c_void;
    fn hk_ai_cancel(handle: *mut c_void);
    fn hk_ai_release(handle: *mut c_void);
}

pub(crate) fn availability() -> i32 {
    unsafe { hk_ai_availability() }
}

pub(crate) fn prewarm() {
    unsafe { hk_ai_prewarm() }
}

fn c_string(text: &str) -> CString {
    let bytes: Vec<u8> = text.bytes().filter(|byte| *byte != 0).collect();
    CString::new(bytes).unwrap_or_default()
}

extern "C" fn on_reply(context: *mut c_void, status: i32, text: *const c_char) {
    if context.is_null() {
        return;
    }
    let sender = unsafe { Box::from_raw(context.cast::<oneshot::Sender<Reply>>()) };
    let text = (!text.is_null()).then(|| {
        unsafe { CStr::from_ptr(text) }
            .to_string_lossy()
            .into_owned()
    });
    let _ = sender.send((status, text));
}

pub(crate) struct Job(NonNull<c_void>);

unsafe impl Send for Job {}

impl Job {
    pub(crate) fn start(
        instructions: &str,
        input: &str,
        schema: &str,
        reply: oneshot::Sender<Reply>,
    ) -> Option<Self> {
        let instructions = c_string(instructions);
        let input = c_string(input);
        let schema = c_string(schema);
        let context = Box::into_raw(Box::new(reply)).cast::<c_void>();
        let handle = unsafe {
            hk_ai_generate(
                instructions.as_ptr(),
                input.as_ptr(),
                schema.as_ptr(),
                on_reply,
                context,
            )
        };
        NonNull::new(handle).map(Self)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            hk_ai_cancel(self.0.as_ptr());
            hk_ai_release(self.0.as_ptr());
        }
    }
}
