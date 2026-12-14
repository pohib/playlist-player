//! Native Windows Explorer file-drop bridge for the Slint window.
//!
//! Slint's in-process DropArea handles drag operations between app elements,
//! while this small Win32 adapter receives files dropped from Explorer.

use anyhow::{bail, Result};
use std::{
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    sync::mpsc::Sender,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Shell::{\n            DefSubclassProc, DragAcceptFiles, DragFinish, DragQueryFileW, HDROP,\n            RemoveWindowSubclass, SetWindowSubclass,\n        },
        WindowsAndMessaging::{WM_DROPFILES, WM_NCDESTROY},
    },
};

const SUBCLASS_ID: usize = 0x5050_4C50;

struct DropState {
    sender: Sender<Vec<PathBuf>>,
}

/// Enable receiving audio files and folders dropped from Windows Explorer.
/// The subclass owns its state until WM_NCDESTROY and releases it there.
pub fn install(hwnd: HWND, sender: Sender<Vec<PathBuf>>) -> Result<()> {
    let state = Box::into_raw(Box::new(DropState { sender }));
    let installed = unsafe {
        SetWindowSubclass(
            hwnd,
            Some(drop_subclass_proc),
            SUBCLASS_ID,
            state as usize,
        )
    };
    if installed == 0 {
        unsafe { drop(Box::from_raw(state)) };
        bail!("Windows could not attach the file-drop handler to the application window");
    }
    unsafe { DragAcceptFiles(hwnd, 1) };
    Ok(())
}

unsafe extern "system" fn drop_subclass_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _subclass_id: usize,
    reference_data: usize,
) -> LRESULT {
    if message == WM_DROPFILES {
        let handle = wparam as HDROP;
        let count = unsafe { DragQueryFileW(handle, u32::MAX, std::ptr::null_mut(), 0) };
        let mut paths = Vec::with_capacity(count as usize);
        for index in 0..count {
            let length = unsafe { DragQueryFileW(handle, index, std::ptr::null_mut(), 0) };
            if length == 0 {
                continue;
            }
            let mut buffer = vec![0_u16; length as usize + 1];
            let written = unsafe {
                DragQueryFileW(handle, index, buffer.as_mut_ptr(), buffer.len() as u32)
            };
            if written > 0 {
                paths.push(PathBuf::from(OsString::from_wide(
                    &buffer[..written as usize],
                )));
            }
        }
        unsafe { DragFinish(handle) };
        if !paths.is_empty() && reference_data != 0 {
            let state = unsafe { &*(reference_data as *const DropState) };
            let _ = state.sender.send(paths);
        }
        return 0;
    }

    if message == WM_NCDESTROY {
        unsafe {
            RemoveWindowSubclass(hwnd, Some(drop_subclass_proc), SUBCLASS_ID);
            DragAcceptFiles(hwnd, 0);
        }
        let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        if reference_data != 0 {
            unsafe { drop(Box::from_raw(reference_data as *mut DropState)) };
        }
        return result;
    }

    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}
