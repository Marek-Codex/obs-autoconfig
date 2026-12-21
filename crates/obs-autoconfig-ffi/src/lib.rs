use autoconfig_core::{
    analyze_upload_samples, backup_status, compile_svg_path, load_backup, recommend, save_backup,
    ui_icon, ProfileBackup, RecommendRequest, UploadSampleInput,
};
use std::ffi::{c_char, CStr, CString};
use std::path::Path;

fn into_c_string(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| CString::new("{}").expect("valid json"))
        .into_raw()
}

fn read_c_str<'a>(ptr: *const c_char) -> &'a str {
    if ptr.is_null() {
        return "";
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap_or("")
}

fn err_json(msg: impl Into<String>) -> *mut c_char {
    into_c_string(serde_json::json!({ "ok": false, "error": msg.into() }).to_string())
}

/// # Safety
/// `ptr` must be null or a pointer previously returned by this library and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn autoconfig_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = CString::from_raw(ptr);
    }
}

#[no_mangle]
pub extern "C" fn autoconfig_get_ui_icon_ops_json(name_utf8: *const c_char) -> *mut c_char {
    let Some((d, vb)) = ui_icon(read_c_str(name_utf8)) else {
        return into_c_string("[]".to_string());
    };
    match compile_svg_path(d, vb) {
        Ok(ops) => into_c_string(serde_json::to_string(&ops).unwrap_or_else(|_| "[]".into())),
        Err(_) => into_c_string("[]".to_string()),
    }
}

#[no_mangle]
pub extern "C" fn autoconfig_analyze_upload_json(samples_json_utf8: *const c_char) -> *mut c_char {
    let input: UploadSampleInput = match serde_json::from_str(read_c_str(samples_json_utf8)) {
        Ok(v) => v,
        Err(e) => return err_json(format!("Invalid upload samples JSON: {e}")),
    };
    match analyze_upload_samples(
        &input.samples_mbps,
        &input.rtt_ms,
        input.multistream_extra_outputs,
    ) {
        Some(analysis) => {
            into_c_string(serde_json::json!({ "ok": true, "analysis": analysis }).to_string())
        }
        None => err_json("No valid upload samples measured."),
    }
}

#[no_mangle]
pub extern "C" fn autoconfig_recommend_json(request_json_utf8: *const c_char) -> *mut c_char {
    let req: RecommendRequest = match serde_json::from_str(read_c_str(request_json_utf8)) {
        Ok(r) => r,
        Err(e) => return err_json(format!("Invalid recommend request: {e}")),
    };
    let rec = recommend(&req);
    into_c_string(serde_json::json!({ "ok": true, "recommendation": rec }).to_string())
}

#[no_mangle]
pub extern "C" fn autoconfig_backup_save_json(
    backup_dir_utf8: *const c_char,
    payload_json_utf8: *const c_char,
) -> *mut c_char {
    let dir = read_c_str(backup_dir_utf8);
    if dir.is_empty() {
        return err_json("Empty backup directory.");
    }
    let backup: ProfileBackup = match serde_json::from_str(read_c_str(payload_json_utf8)) {
        Ok(b) => b,
        Err(e) => return err_json(format!("Invalid backup payload: {e}")),
    };
    match save_backup(Path::new(dir), backup) {
        Ok(path) => into_c_string(
            serde_json::json!({ "ok": true, "path": path.to_string_lossy() }).to_string(),
        ),
        Err(e) => err_json(e),
    }
}

#[no_mangle]
pub extern "C" fn autoconfig_backup_status_json(
    backup_dir_utf8: *const c_char,
    profile_name_utf8: *const c_char,
) -> *mut c_char {
    let st = backup_status(
        Path::new(read_c_str(backup_dir_utf8)),
        read_c_str(profile_name_utf8),
    );
    into_c_string(serde_json::to_string(&st).unwrap_or_else(|_| "{}".to_string()))
}

#[no_mangle]
pub extern "C" fn autoconfig_backup_load_json(
    backup_dir_utf8: *const c_char,
    profile_name_utf8: *const c_char,
) -> *mut c_char {
    match load_backup(
        Path::new(read_c_str(backup_dir_utf8)),
        read_c_str(profile_name_utf8),
    ) {
        Ok(b) => into_c_string(serde_json::json!({ "ok": true, "backup": b }).to_string()),
        Err(e) => err_json(e),
    }
}
