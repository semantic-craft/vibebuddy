use crate::appkit::*;
use std::collections::BTreeMap;

pub struct MacosHttpClient;

impl MacosHttpClient {
    pub fn execute(
        url: &str,
        method: &str,
        headers: &[(String, String)],
        body: &[u8],
        timeout_secs: f64,
    ) -> Result<(u16, BTreeMap<String, String>, Vec<u8>), String> {
        #[cfg(target_os = "macos")]
        unsafe {
            type MsgSendCstr = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_char,
            ) -> *const std::ffi::c_void;
            type MsgSendObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendReqInit = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                usize,
                f64,
            ) -> *const std::ffi::c_void;
            type MsgSendVoidObj =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void, *const std::ffi::c_void);
            type MsgSendVoidTwoObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
            );
            type MsgSendDataBytes = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const u8,
                usize,
            ) -> *const std::ffi::c_void;
            type MsgSendSyncReq = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                *mut *const std::ffi::c_void,
                *mut *const std::ffi::c_void,
            ) -> *const std::ffi::c_void;
            type MsgSendNoArgObj =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> *const std::ffi::c_void;
            type MsgSendNoArgCstr =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> *const std::ffi::c_char;
            type MsgSendNoArgIsize =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> isize;
            type MsgSendNoArgUsize =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> usize;
            type MsgSendNoArgBytes =
                unsafe extern "C" fn(*const std::ffi::c_void, *const std::ffi::c_void) -> *const u8;
            type MsgSendIndexObj = unsafe extern "C" fn(
                *const std::ffi::c_void,
                *const std::ffi::c_void,
                usize,
            ) -> *const std::ffi::c_void;

            let pool = objc_autoreleasePoolPush();
            let ns_str_cls = objc_getClass(b"NSString\0".as_ptr().cast());
            let ns_url_cls = objc_getClass(b"NSURL\0".as_ptr().cast());
            let ns_req_cls = objc_getClass(b"NSMutableURLRequest\0".as_ptr().cast());
            let ns_data_cls = objc_getClass(b"NSData\0".as_ptr().cast());
            let ns_conn_cls = objc_getClass(b"NSURLConnection\0".as_ptr().cast());

            if ns_str_cls.is_null()
                || ns_url_cls.is_null()
                || ns_req_cls.is_null()
                || ns_data_cls.is_null()
                || ns_conn_cls.is_null()
            {
                objc_autoreleasePoolPop(pool);
                return Err("Foundation networking classes unavailable".to_string());
            }

            let sel_str_utf8 = sel_registerName(b"stringWithUTF8String:\0".as_ptr().cast());
            let sel_url_str = sel_registerName(b"URLWithString:\0".as_ptr().cast());
            let sel_req_init = sel_registerName(
                b"requestWithURL:cachePolicy:timeoutInterval:\0"
                    .as_ptr()
                    .cast(),
            );
            let sel_set_method = sel_registerName(b"setHTTPMethod:\0".as_ptr().cast());
            let sel_set_header =
                sel_registerName(b"setValue:forHTTPHeaderField:\0".as_ptr().cast());
            let sel_data_bytes = sel_registerName(b"dataWithBytes:length:\0".as_ptr().cast());
            let sel_set_body = sel_registerName(b"setHTTPBody:\0".as_ptr().cast());
            let sel_send_sync = sel_registerName(
                b"sendSynchronousRequest:returningResponse:error:\0"
                    .as_ptr()
                    .cast(),
            );
            let sel_loc_desc = sel_registerName(b"localizedDescription\0".as_ptr().cast());
            let sel_utf8 = sel_registerName(b"UTF8String\0".as_ptr().cast());
            let sel_status_code = sel_registerName(b"statusCode\0".as_ptr().cast());
            let sel_all_headers = sel_registerName(b"allHeaderFields\0".as_ptr().cast());
            let sel_all_keys = sel_registerName(b"allKeys\0".as_ptr().cast());
            let sel_count = sel_registerName(b"count\0".as_ptr().cast());
            let sel_obj_at = sel_registerName(b"objectAtIndex:\0".as_ptr().cast());
            let sel_obj_for = sel_registerName(b"objectForKey:\0".as_ptr().cast());
            let sel_description = sel_registerName(b"description\0".as_ptr().cast());
            let sel_length = sel_registerName(b"length\0".as_ptr().cast());
            let sel_bytes = sel_registerName(b"bytes\0".as_ptr().cast());

            let msg_cstr: MsgSendCstr =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_obj: MsgSendObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_req_init: MsgSendReqInit =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void_obj: MsgSendVoidObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_void_two_obj: MsgSendVoidTwoObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_data_bytes: MsgSendDataBytes =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_sync_req: MsgSendSyncReq =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_obj: MsgSendNoArgObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_cstr: MsgSendNoArgCstr =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_isize: MsgSendNoArgIsize =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_usize: MsgSendNoArgUsize =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_no_arg_bytes: MsgSendNoArgBytes =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let msg_index_obj: MsgSendIndexObj =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());

            let make_nsstr = |s: &str| -> Option<*const std::ffi::c_void> {
                let clean = s.replace('\0', "");
                let c = std::ffi::CString::new(clean).ok()?;
                let ptr = msg_cstr(ns_str_cls, sel_str_utf8, c.as_ptr());
                if ptr.is_null() {
                    None
                } else {
                    Some(ptr)
                }
            };

            let read_nsstr = |obj: *const std::ffi::c_void| -> Option<String> {
                if obj.is_null() {
                    return None;
                }
                let desc = msg_no_arg_obj(obj, sel_description);
                let target = if desc.is_null() { obj } else { desc };
                let c_ptr = msg_no_arg_cstr(target, sel_utf8);
                if c_ptr.is_null() {
                    None
                } else {
                    Some(std::ffi::CStr::from_ptr(c_ptr).to_string_lossy().into_owned())
                }
            };

            let Some(ns_url_str) = make_nsstr(url) else {
                objc_autoreleasePoolPop(pool);
                return Err("invalid URL string".to_string());
            };
            let ns_url = msg_obj(ns_url_cls, sel_url_str, ns_url_str);
            if ns_url.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err(format!("NSURL rejected url: {url}"));
            }

            let req = msg_req_init(ns_req_cls, sel_req_init, ns_url, 1usize, timeout_secs.max(1.0));
            if req.is_null() {
                objc_autoreleasePoolPop(pool);
                return Err("NSMutableURLRequest creation failed".to_string());
            }

            if let Some(ns_method) = make_nsstr(method) {
                msg_void_obj(req, sel_set_method, ns_method);
            }

            for (k, v) in headers {
                if let (Some(nk), Some(nv)) = (make_nsstr(k), make_nsstr(v)) {
                    msg_void_two_obj(req, sel_set_header, nv, nk);
                }
            }

            if !body.is_empty() {
                let ns_body = msg_data_bytes(ns_data_cls, sel_data_bytes, body.as_ptr(), body.len());
                if !ns_body.is_null() {
                    msg_void_obj(req, sel_set_body, ns_body);
                }
            }

            let mut resp_ptr: *const std::ffi::c_void = std::ptr::null();
            let mut err_ptr: *const std::ffi::c_void = std::ptr::null();
            let data_ptr = msg_sync_req(
                ns_conn_cls,
                sel_send_sync,
                req,
                &mut resp_ptr,
                &mut err_ptr,
            );

            if data_ptr.is_null() && !err_ptr.is_null() {
                let desc_obj = msg_no_arg_obj(err_ptr, sel_loc_desc);
                let msg = read_nsstr(desc_obj).unwrap_or_else(|| "NSURLConnection error".to_string());
                objc_autoreleasePoolPop(pool);
                return Err(msg);
            }

            let status_code = if resp_ptr.is_null() {
                200u16
            } else {
                msg_no_arg_isize(resp_ptr, sel_status_code).clamp(0, 999) as u16
            };

            let mut out_headers = BTreeMap::new();
            if !resp_ptr.is_null() {
                let hdr_dict = msg_no_arg_obj(resp_ptr, sel_all_headers);
                if !hdr_dict.is_null() {
                    let keys_arr = msg_no_arg_obj(hdr_dict, sel_all_keys);
                    if !keys_arr.is_null() {
                        let count = msg_no_arg_usize(keys_arr, sel_count);
                        for i in 0..count {
                            let k_obj = msg_index_obj(keys_arr, sel_obj_at, i);
                            let v_obj = msg_obj(hdr_dict, sel_obj_for, k_obj);
                            if let (Some(k_str), Some(v_str)) = (read_nsstr(k_obj), read_nsstr(v_obj)) {
                                out_headers.insert(k_str.to_ascii_lowercase(), v_str);
                            }
                        }
                    }
                }
            }

            let out_bytes = if data_ptr.is_null() {
                Vec::new()
            } else {
                let len = msg_no_arg_usize(data_ptr, sel_length);
                let ptr = msg_no_arg_bytes(data_ptr, sel_bytes);
                if len == 0 || ptr.is_null() {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(ptr, len).to_vec()
                }
            };

            objc_autoreleasePoolPop(pool);
            Ok((status_code, out_headers, out_bytes))
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (url, method, headers, body, timeout_secs);
            Err("MacosHttpClient is only supported on macOS".to_string())
        }
    }
}
