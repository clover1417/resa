use super::*;
use std::{io, ptr};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::TOKEN_QUERY,
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        },
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_USER, TokenUser,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

fn sid() -> Result<String> {
    let mut size = 0;
    // TOKEN_USER contains a pointer into the same aligned buffer.
    unsafe {
        use std::os::windows::io::{FromRawHandle, OwnedHandle};
        let mut token = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let _guard = OwnedHandle::from_raw_handle(token);
        GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut size);
        ensure!(
            size as usize >= size_of::<TOKEN_USER>(),
            "invalid token size"
        );
        let mut buf = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
        if GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size, &mut size) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let mut name = ptr::null_mut();
        if ConvertSidToStringSidW((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut name) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let mut len = 0;
        while *name.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16(std::slice::from_raw_parts(name, len));
        LocalFree(name.cast());
        Ok(text?)
    }
}

pub fn socket() -> Result<PathBuf> {
    Ok(format!(r"\\.\pipe\resa-core-{}", sid()?).into())
}
pub fn pipe(first: bool) -> Result<NamedPipeServer> {
    let path = socket()?;
    let id = path
        .to_str()
        .unwrap()
        .strip_prefix(r"\\.\pipe\resa-core-")
        .unwrap();
    let acl: Vec<u16> = format!("D:P(A;;GA;;;{id})\0").encode_utf16().collect();
    let mut desc = ptr::null_mut();
    // CreateNamedPipe copies the descriptor before returning.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            acl.as_ptr(),
            1,
            &mut desc,
            ptr::null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        let mut attr = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: desc,
            bInheritHandle: 0,
        };
        let result = ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(&path, ptr::from_mut(&mut attr).cast());
        LocalFree(desc);
        Ok(result?)
    }
}
