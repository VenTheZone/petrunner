use super::wrong;
use std::fs::{self, File};
use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::AsRawSocket;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, LocalFree};
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT};
use windows_sys::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows_sys::Win32::Security::{ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, EqualSid, GetAce, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner, GetTokenInformation, IsWellKnownSid, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser, WinBuiltinAdministratorsSid, WinLocalSystemSid};
use windows_sys::Win32::Storage::FileSystem::{CreateDirectoryW, FILE_ATTRIBUTE_REPARSE_POINT};
use windows_sys::Win32::System::IO::CancelIoEx;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub type Stream = TcpStream;
pub type Listener = TcpListener;
pub const LEFT: &[&str] = &["door", "door.new"];
const DOOR: usize = 2 + 32;
const ALLOWS: u8 = 0;
const DENIES: u8 = 1;

pub fn folder() -> PathBuf {
    let set = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let local = set("LOCALAPPDATA").or_else(|| set("USERPROFILE").map(|home| home.join(r"AppData\Local")));
    local.unwrap_or_else(std::env::temp_dir).join("petrunner").join("door")
}

fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> { text.as_ref().encode_wide().chain([0]).collect() }

fn me() -> io::Result<Vec<u64>> {
    let mut token = null_mut();
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 { return Err(io::Error::last_os_error()); }
        let (mut user, mut length) = (vec![0u64; 32], 0);
        let ok = GetTokenInformation(token, TokenUser, user.as_mut_ptr().cast(), 256, &mut length);
        let why = io::Error::last_os_error();
        CloseHandle(token);
        if ok == 0 { Err(why) } else { Ok(user) }
    }
}
fn sid(user: &[u64]) -> PSID {
    unsafe { (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid }
}

fn descriptor(rights: &str) -> io::Result<PSECURITY_DESCRIPTOR> {
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    let ok = unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(rights).as_ptr(), SDDL_REVISION_1, &mut descriptor, null_mut()) };
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(descriptor) }
}

pub fn create(folder: &Path, rights: &str) -> io::Result<bool> {
    let descriptor = descriptor(rights)?;
    let with = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor, bInheritHandle: 0 };
    unsafe {
        let made = CreateDirectoryW(wide(folder).as_ptr(), &with);
        let why = io::Error::last_os_error();
        LocalFree(descriptor);
        match made { 0 if why.raw_os_error() == Some(ERROR_ALREADY_EXISTS as i32) => Ok(false), 0 => Err(why), _ => Ok(true) }
    }
}

pub fn name() -> io::Result<String> {
    let (user, mut text) = (me()?, null_mut::<u16>());
    unsafe {
        if ConvertSidToStringSidW(sid(&user), &mut text) == 0 { return Err(io::Error::last_os_error()); }
        let length = (0..).take_while(|&i| *text.add(i) != 0).count();
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        Ok(name)
    }
}

fn alone() -> io::Result<String> { name().map(|me| format!("O:{me}D:P(A;OICI;FA;;;{me})(A;OICI;FA;;;SY)")) }

unsafe fn lets_in_only(descriptor: PSECURITY_DESCRIPTOR, user: PSID) -> bool {
    let (mut owner, mut list): (PSID, *mut ACL) = (null_mut(), null_mut());
    let (mut there, mut by_default) = (0, 0);
    unsafe {
        if GetSecurityDescriptorOwner(descriptor, &mut owner, &mut by_default) == 0 || GetSecurityDescriptorDacl(descriptor, &mut there, &mut list, &mut by_default) == 0 { return false; }
        if there == 0 || list.is_null() || owner.is_null() || EqualSid(owner, user) == 0 { return false; }
        (0..(*list).AceCount).all(|i| {
            let mut rule = null_mut();
            if GetAce(list, i.into(), &mut rule) == 0 { return false; }
            let rule = rule.cast::<ACCESS_ALLOWED_ACE>();
            match (*rule).Header.AceType {
                ALLOWS => {
                    let who: PSID = (&raw mut (*rule).SidStart).cast();
                    EqualSid(who, user) != 0 || IsWellKnownSid(who, WinLocalSystemSid) != 0 || IsWellKnownSid(who, WinBuiltinAdministratorsSid) != 0
                }
                DENIES => true,
                _ => false,
            }
        })
    }
}

fn private_to_me(folder: &Path) -> io::Result<bool> {
    let user = me()?;
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    unsafe {
        let failed = GetNamedSecurityInfoW(wide(folder).as_ptr(), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION, null_mut(), null_mut(), null_mut(), null_mut(), &mut descriptor);
        if failed != 0 { return Err(io::Error::from_raw_os_error(failed as i32)); }
        let private = lets_in_only(descriptor, sid(&user));
        LocalFree(descriptor);
        Ok(private)
    }
}

pub fn mine(folder: &Path) -> Result<(), String> {
    let m = fs::symlink_metadata(folder).map_err(wrong("the door folder"))?;
    if m.is_dir() && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 && private_to_me(folder).map_err(wrong("the door folder"))? { Ok(()) }
    else { Err(format!("the door folder is refused, it is not yours alone: {}", folder.display())) }
}

pub fn make(folder: &Path) -> Result<(), String> {
    let error = wrong("the door folder");
    if let Some(parent) = folder.parent() { fs::create_dir_all(parent).map_err(&error)?; }
    alone().and_then(|rights| create(folder, &rights)).map_err(&error)?;
    mine(folder)
}

pub fn private(options: &mut fs::OpenOptions) -> &mut fs::OpenOptions { options }

pub fn random(into: &mut [u8]) -> io::Result<()> {
    let failed = unsafe { BCryptGenRandom(null_mut(), into.as_mut_ptr(), into.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if failed == 0 { Ok(()) } else { Err(io::ErrorKind::Other.into()) }
}

pub fn listen(folder: &Path, key: &[u8; 32]) -> Result<Listener, String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(wrong("the door"))?;
    let port = listener.local_addr().map_err(wrong("the door"))?.port();
    let new = folder.join("door.new");
    File::options().write(true).create_new(true).open(&new).and_then(|mut f| f.write_all(&[&port.to_le_bytes()[..], key].concat()))
        .and_then(|()| fs::rename(&new, folder.join("door"))).map_err(wrong("the key"))?;
    Ok(listener)
}

pub fn end(stream: &Stream) {
    let _ = stream.shutdown(std::net::Shutdown::Both);
    unsafe { CancelIoEx(stream.as_raw_socket() as usize as _, std::ptr::null()) };
}

pub fn connect(folder: &Path) -> Option<(Stream, Vec<u8>)> {
    let lock = File::open(folder.join("lock")).ok()?;
    if !matches!(lock.try_lock_shared(), Err(fs::TryLockError::WouldBlock)) { return None; }
    let all = fs::read(folder.join("door")).ok().filter(|all| all.len() == DOOR)?;
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, u16::from_le_bytes([all[0], all[1]])));
    Some((TcpStream::connect_timeout(&at, Duration::from_secs(2)).ok()?, all[2..].to_vec()))
}

#[cfg(test)]
pub mod test {
    pub use super::{create, name};
    use super::*;
    pub fn read(folder: &Path) -> (u16, Vec<u8>) {
        let all = fs::read(folder.join("door")).unwrap();
        assert_eq!(all.len(), DOOR);
        (u16::from_le_bytes([all[0], all[1]]), all[2..].to_vec())
    }
    pub fn judged(rights: &str) -> bool {
        let (made, user) = (descriptor(rights).unwrap(), me().unwrap());
        unsafe {
            let private = lets_in_only(made, sid(&user));
            LocalFree(made);
            private
        }
    }
}
