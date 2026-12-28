use crate::error::AppError;
use crate::models::Language;
use std::path::Path;

pub const JUMP_LIST_APP_ID: &str = "io.reelfinch.desktop";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JumpListTaskSpec {
    pub title: String,
    pub args: String,
}

/// Strictly static Jump List tasks: ZERO recent URLs, ZERO filenames, ZERO video titles.
pub fn static_jump_list_tasks(lang: Language) -> Vec<JumpListTaskSpec> {
    match lang {
        Language::Ar => vec![
            JumpListTaskSpec {
                title: "تنزيل جديد".to_string(),
                args: "--action new_download".to_string(),
            },
            JumpListTaskSpec {
                title: "فتح الطابور".to_string(),
                args: "--action open_queue".to_string(),
            },
            JumpListTaskSpec {
                title: "فتح المكتبة".to_string(),
                args: "--action open_library".to_string(),
            },
            JumpListTaskSpec {
                title: "إيقاف / استئناف الكل".to_string(),
                args: "--action toggle_pause_all".to_string(),
            },
        ],
        Language::En => vec![
            JumpListTaskSpec {
                title: "New Download".to_string(),
                args: "--action new_download".to_string(),
            },
            JumpListTaskSpec {
                title: "Open Queue".to_string(),
                args: "--action open_queue".to_string(),
            },
            JumpListTaskSpec {
                title: "Open Library".to_string(),
                args: "--action open_library".to_string(),
            },
            JumpListTaskSpec {
                title: "Pause / Resume All".to_string(),
                args: "--action toggle_pause_all".to_string(),
            },
        ],
    }
}

#[cfg(windows)]
mod win_jumplist {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };

    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct PropertyKey {
        fmtid: Guid,
        pid: u32,
    }

    #[repr(C)]
    struct PropVariantPtr {
        vt: u16,
        r1: u16,
        r2: u16,
        r3: u16,
        pwsz: *const u16,
        pad: usize,
    }

    // CLSID_DestinationList {77f10cf0-3db5-4966-b520-b7c54fd35ed6}
    const CLSID_DEST_LIST: Guid = Guid {
        data1: 0x77F10CF0,
        data2: 0x3DB5,
        data3: 0x4966,
        data4: [0xB5, 0x20, 0xB7, 0xC5, 0x4F, 0xD3, 0x5E, 0xD6],
    };
    // IID_ICustomDestinationList {6332debf-87b5-4670-90c0-5e57b408a49e}
    const IID_CUSTOM_DEST_LIST: Guid = Guid {
        data1: 0x6332DEBF,
        data2: 0x87B5,
        data3: 0x4670,
        data4: [0x90, 0xC0, 0x5E, 0x57, 0xB4, 0x08, 0xA4, 0x9E],
    };
    // CLSID_EnumerableObjectCollection {2d3468c1-36a7-43b6-ac24-d3f02fd9607a}
    const CLSID_OBJ_COLL: Guid = Guid {
        data1: 0x2D3468C1,
        data2: 0x36A7,
        data3: 0x43B6,
        data4: [0xAC, 0x24, 0xD3, 0xF0, 0x2F, 0xD9, 0x60, 0x7A],
    };
    // IID_IObjectCollection {5632b1a4-e38a-400a-928a-d4cd63230295}
    const IID_OBJ_COLL: Guid = Guid {
        data1: 0x5632B1A4,
        data2: 0xE38A,
        data3: 0x400A,
        data4: [0x92, 0x8A, 0xD4, 0xCD, 0x63, 0x23, 0x02, 0x95],
    };
    // IID_IObjectArray {92CA9DCD-5622-4bba-A805-5E9F541BD8C9}
    const IID_OBJ_ARRAY: Guid = Guid {
        data1: 0x92CA9DCD,
        data2: 0x5622,
        data3: 0x4BBA,
        data4: [0xA8, 0x05, 0x5E, 0x9F, 0x54, 0x1B, 0xD8, 0xC9],
    };
    // CLSID_ShellLink {00021401-0000-0000-C000-000000000046}
    const CLSID_SHELL_LINK: Guid = Guid {
        data1: 0x00021401,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    // IID_IShellLinkW {000214F9-0000-0000-C000-000000000046}
    const IID_SHELL_LINK_W: Guid = Guid {
        data1: 0x000214F9,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    // IID_IPropertyStore {886d8eeb-8cf2-4446-8d02-cdba1dbdcf99}
    const IID_PROP_STORE: Guid = Guid {
        data1: 0x886D8EEB,
        data2: 0x8CF2,
        data3: 0x4446,
        data4: [0x8D, 0x02, 0xCD, 0xBA, 0x1D, 0xBD, 0xCF, 0x99],
    };
    // PKEY_Title {F29F85E0-4FF9-1068-AB91-08002B27B3D9}, pid 2
    const PKEY_TITLE: PropertyKey = PropertyKey {
        fmtid: Guid {
            data1: 0xF29F85E0,
            data2: 0x4FF9,
            data3: 0x1068,
            data4: [0xAB, 0x91, 0x08, 0x00, 0x2B, 0x27, 0xB3, 0xD9],
        },
        pid: 2,
    };

    #[repr(C)]
    struct IUnknownVtbl {
        qi: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
    }

    #[repr(C)]
    struct IDestListVtbl {
        base: IUnknownVtbl,
        set_app_id: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        begin_list: unsafe extern "system" fn(*mut c_void, *mut u32, *const Guid, *mut *mut c_void) -> i32,
        append_category: usize,
        append_known_category: usize,
        add_user_tasks: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32,
        commit_list: unsafe extern "system" fn(*mut c_void) -> i32,
        get_removed_destinations: usize,
        delete_list: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        abort_list: unsafe extern "system" fn(*mut c_void) -> i32,
    }

    #[repr(C)]
    struct IObjCollVtbl {
        base: IUnknownVtbl,
        get_count: usize,
        get_at: usize,
        add_object: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32,
        add_from_array: usize,
        remove_object_at: usize,
        clear: usize,
    }

    #[repr(C)]
    struct IShellLinkWVtbl {
        base: IUnknownVtbl,
        get_path: usize,
        get_id_list: usize,
        set_id_list: usize,
        get_description: usize,
        set_description: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        get_working_dir: usize,
        set_working_dir: usize,
        get_arguments: usize,
        set_arguments: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
        get_hotkey: usize,
        set_hotkey: usize,
        get_show_cmd: usize,
        set_show_cmd: usize,
        get_icon_location: usize,
        set_icon_location: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32,
        set_relative_path: usize,
        resolve: usize,
        set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> i32,
    }

    #[repr(C)]
    struct IPropStoreVtbl {
        base: IUnknownVtbl,
        get_count: usize,
        get_at: usize,
        get_value: usize,
        set_value: unsafe extern "system" fn(*mut c_void, *const PropertyKey, *const PropVariantPtr) -> i32,
        commit: unsafe extern "system" fn(*mut c_void) -> i32,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn apply(exe_path: &Path, lang: Language, app_id: &str) -> Result<(), AppError> {
        unsafe {
            let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut dest_ptr: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(
                &CLSID_DEST_LIST as *const Guid as *const _,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_CUSTOM_DEST_LIST as *const Guid as *const _,
                &mut dest_ptr,
            );
            if hr != 0 || dest_ptr.is_null() {
                return Err(AppError::internal(format!("ICustomDestinationList init failed (0x{hr:08x})")));
            }
            let dvtbl = *(dest_ptr as *const *const IDestListVtbl);
            let app_id_w = wide(app_id);
            let _ = ((*dvtbl).set_app_id)(dest_ptr, app_id_w.as_ptr());

            let mut max_slots: u32 = 0;
            let mut removed_ptr: *mut c_void = std::ptr::null_mut();
            let bhr = ((*dvtbl).begin_list)(dest_ptr, &mut max_slots, &IID_OBJ_ARRAY, &mut removed_ptr);
            if !removed_ptr.is_null() {
                let rvtbl = *(removed_ptr as *const *const IUnknownVtbl);
                let _ = ((*rvtbl).release)(removed_ptr);
            }
            if bhr != 0 {
                let _ = ((*dvtbl).base.release)(dest_ptr);
                return Err(AppError::internal(format!("BeginList failed (0x{bhr:08x})")));
            }

            let mut coll_ptr: *mut c_void = std::ptr::null_mut();
            let chr = CoCreateInstance(
                &CLSID_OBJ_COLL as *const Guid as *const _,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_OBJ_COLL as *const Guid as *const _,
                &mut coll_ptr,
            );
            if chr != 0 || coll_ptr.is_null() {
                let _ = ((*dvtbl).abort_list)(dest_ptr);
                let _ = ((*dvtbl).base.release)(dest_ptr);
                return Err(AppError::internal("IObjectCollection init failed."));
            }
            let cvtbl = *(coll_ptr as *const *const IObjCollVtbl);
            let exe_w = wide(&exe_path.to_string_lossy());

            for task in static_jump_list_tasks(lang) {
                let mut link_ptr: *mut c_void = std::ptr::null_mut();
                let lhr = CoCreateInstance(
                    &CLSID_SHELL_LINK as *const Guid as *const _,
                    std::ptr::null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_SHELL_LINK_W as *const Guid as *const _,
                    &mut link_ptr,
                );
                if lhr != 0 || link_ptr.is_null() {
                    continue;
                }
                let lvtbl = *(link_ptr as *const *const IShellLinkWVtbl);
                let args_w = wide(&task.args);
                let title_w = wide(&task.title);
                let _ = ((*lvtbl).set_path)(link_ptr, exe_w.as_ptr());
                let _ = ((*lvtbl).set_arguments)(link_ptr, args_w.as_ptr());
                let _ = ((*lvtbl).set_description)(link_ptr, title_w.as_ptr());
                let _ = ((*lvtbl).set_icon_location)(link_ptr, exe_w.as_ptr(), 0);

                let mut ps_ptr: *mut c_void = std::ptr::null_mut();
                if ((*lvtbl).base.qi)(link_ptr, &IID_PROP_STORE, &mut ps_ptr) == 0 && !ps_ptr.is_null() {
                    let pvtbl = *(ps_ptr as *const *const IPropStoreVtbl);
                    let pv = PropVariantPtr {
                        vt: 31, // VT_LPWSTR
                        r1: 0,
                        r2: 0,
                        r3: 0,
                        pwsz: title_w.as_ptr(),
                        pad: 0,
                    };
                    let _ = ((*pvtbl).set_value)(ps_ptr, &PKEY_TITLE, &pv);
                    let _ = ((*pvtbl).commit)(ps_ptr);
                    let _ = ((*pvtbl).base.release)(ps_ptr);
                }

                let _ = ((*cvtbl).add_object)(coll_ptr, link_ptr);
                let _ = ((*lvtbl).base.release)(link_ptr);
            }

            let ahr = ((*dvtbl).add_user_tasks)(dest_ptr, coll_ptr);
            let commit_hr = if ahr == 0 {
                ((*dvtbl).commit_list)(dest_ptr)
            } else {
                let _ = ((*dvtbl).abort_list)(dest_ptr);
                ahr
            };
            let _ = ((*cvtbl).base.release)(coll_ptr);
            let _ = ((*dvtbl).base.release)(dest_ptr);

            if commit_hr != 0 {
                return Err(AppError::internal(format!("CommitList failed (0x{commit_hr:08x})")));
            }
            Ok(())
        }
    }

    pub fn clear(app_id: &str) -> Result<(), AppError> {
        unsafe {
            let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut dest_ptr: *mut c_void = std::ptr::null_mut();
            let hr = CoCreateInstance(
                &CLSID_DEST_LIST as *const Guid as *const _,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_CUSTOM_DEST_LIST as *const Guid as *const _,
                &mut dest_ptr,
            );
            if hr != 0 || dest_ptr.is_null() {
                return Ok(());
            }
            let dvtbl = *(dest_ptr as *const *const IDestListVtbl);
            let app_id_w = wide(app_id);
            let _ = ((*dvtbl).delete_list)(dest_ptr, app_id_w.as_ptr());
            let _ = ((*dvtbl).base.release)(dest_ptr);
            Ok(())
        }
    }
}

pub fn apply_static_jump_list(exe_path: &Path, lang: Language) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        win_jumplist::apply(exe_path, lang, JUMP_LIST_APP_ID)
    }
    #[cfg(not(windows))]
    {
        let _ = (exe_path, lang);
        Ok(())
    }
}

pub fn clear_jump_list() -> Result<(), AppError> {
    #[cfg(windows)]
    {
        win_jumplist::clear(JUMP_LIST_APP_ID)
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jump_list_contains_only_static_actions_zero_urls_or_titles() {
        for lang in [Language::Ar, Language::En] {
            let tasks = static_jump_list_tasks(lang);
            assert_eq!(tasks.len(), 4);
            for t in tasks {
                assert!(t.args.starts_with("--action "));
                assert!(!t.args.contains("http"));
                assert!(!t.title.contains("http"));
            }
        }
    }
}
