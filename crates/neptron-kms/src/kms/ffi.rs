//! Every `unsafe` call of the backend: taking a descriptor by number, libgbm,
//! and the pointers that EGL gets.
//!
//! A [`Bo`] exists only between [`Gbm::lock_front`] and [`Gbm::release`],
//! and only for the surface of the [`Gbm`] that made it. Each call below
//! relies on that.

use std::ffi::c_void;
use std::os::fd::{AsRawFd as _, BorrowedFd, FromRawFd as _, OwnedFd, RawFd};
use std::os::linux::fs::MetadataExt as _;
use std::os::unix::fs::FileTypeExt as _;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};

use gbm_sys as gbm;
use neptron_gfx::gles::GbmTarget;

use super::KmsError;
use crate::{DRM_MAJOR, STANDARD_FD_MAX, is_drm_node};

/// How the surface was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinearBy {
    /// The surface was made with a modifier list
    /// ([`crate::accepted_modifiers`]).
    Modifier,
    /// The list was empty, or GBM refused it; the surface was made with
    /// the usage flag `GBM_BO_USE_LINEAR`.
    UsageFlag,
}

/// Takes the descriptor `fd` that the launcher passed, once per process
/// for each number.
///
/// The launcher contract: each number in `NEPTRON_DRM_FD` names a DRM
/// device that the launcher opened for this process and that no other code
/// of the process uses. Every check runs before the process owns the
/// descriptor, so a wrong number is refused and its descriptor stays open
/// and untouched, and a number is marked as taken only for a DRM device.
pub(super) fn take_launcher_fd(fd: RawFd) -> Result<OwnedFd, KmsError> {
    check_launcher_fd(fd)?;
    {
        // The list holds plain numbers, so a panic of another holder
        // leaves it whole.
        let mut taken = LAUNCHER_FDS_TAKEN
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if taken.contains(&fd) {
            return Err(KmsError::LauncherFdTaken { fd });
        }
        taken.push(fd);
    }
    // SAFETY: /proc/self/fd shows that fd is open and a DRM device. The
    // launcher contract says that no other code of the process owns it,
    // and the list above lets the process take each number only once, so
    // this OwnedFd is its one owner.
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };
    // The launcher passes the descriptor open across its exec. A child of
    // the frontend, such as the mount command, must not get the DRM master
    // too.
    rustix::io::fcntl_setfd(&owned, rustix::io::FdFlags::CLOEXEC).map_err(|e| KmsError::Io {
        operation: "mark the launcher descriptor close-on-exec",
        source: e.into(),
    })?;
    Ok(owned)
}

/// Marks the descriptor `fd` that the launcher passed close-on-exec, with
/// no take, after the checks of [`take_launcher_fd`].
pub(super) fn launcher_fd_close_on_exec(fd: RawFd) -> Result<(), KmsError> {
    check_launcher_fd(fd)?;
    // SAFETY: /proc/self/fd shows that fd is open. The borrow lasts only
    // for the one fcntl call below, and no code of the process closes a
    // descriptor of the launcher before it takes it, so fd stays open for
    // the whole borrow.
    let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
    rustix::io::fcntl_setfd(borrowed, rustix::io::FdFlags::CLOEXEC).map_err(|e| KmsError::Io {
        operation: "mark the launcher descriptor close-on-exec",
        source: e.into(),
    })
}

static LAUNCHER_FDS_TAKEN: Mutex<Vec<RawFd>> = Mutex::new(Vec::new());

/// The checks of a descriptor of the launcher before any use: a number
/// above the standard ones, open, and a DRM device.
fn check_launcher_fd(fd: RawFd) -> Result<(), KmsError> {
    if fd < 0 {
        return Err(KmsError::NotOpen { fd });
    }
    if fd <= STANDARD_FD_MAX {
        return Err(KmsError::StandardFd { fd });
    }
    // stat through /proc follows the descriptor to its file and borrows
    // nothing.
    let meta =
        std::fs::metadata(format!("/proc/self/fd/{fd}")).map_err(|_| KmsError::NotOpen { fd })?;
    if !is_drm_node(meta.file_type().is_char_device(), meta.st_rdev()) {
        return Err(KmsError::NotDrm {
            reason: format!("descriptor {fd} is not a character device of major {DRM_MAJOR}"),
        });
    }
    Ok(())
}

/// Takes the out-fence descriptor that the kernel wrote during a commit.
pub(super) fn take_fence(fd: i32) -> Option<OwnedFd> {
    if fd < 0 {
        return None;
    }
    // SAFETY: the kernel created this descriptor in the atomic commit that
    // just returned and wrote its number only into the caller's slot, so
    // no other code of the process knows it.
    Some(unsafe { OwnedFd::from_raw_fd(fd) })
}

/// A GBM device on a duplicate of the display's descriptor.
pub(super) struct GbmDevice {
    device: NonNull<gbm::gbm_device>,
    // Dropped after the device, which uses it.
    _fd: OwnedFd,
}

/// One XRGB8888 scanout surface on a [`GbmDevice`].
pub(super) struct Gbm {
    surface: NonNull<gbm::gbm_surface>,
    // Dropped after the surface, which was made on it.
    device: Rc<GbmDevice>,
    linear_by: LinearBy,
    /// The modifier list of the surface; empty for a surface made with the
    /// linear usage flag.
    offered: Vec<u64>,
}

/// One buffer of the surface, locked for scanout. Not `Clone`: it goes back
/// to the surface exactly once, through [`Gbm::release`].
pub(super) struct Bo(NonNull<gbm::gbm_bo>);

/// What the kernel needs to know of a buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct BoInfo {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub handle: u32,
}

const USE_SCANOUT: u32 = 1 << 0;
const USE_RENDERING: u32 = 1 << 2;
const USE_LINEAR: u32 = 1 << 4;

impl GbmDevice {
    /// A device on `fd`, a duplicate of the display's descriptor.
    pub(super) fn new(fd: OwnedFd) -> Result<GbmDevice, KmsError> {
        // SAFETY: fd is an open DRM descriptor that this value owns and
        // keeps open for as long as the device lives.
        let device = NonNull::new(unsafe { gbm::gbm_create_device(fd.as_raw_fd()) }).ok_or(
            KmsError::Gbm {
                operation: "gbm_create_device",
                reason: std::io::Error::last_os_error().to_string(),
            },
        )?;
        Ok(GbmDevice { device, _fd: fd })
    }

    /// The number of planes of an XRGB8888 buffer with `modifier`, as GBM
    /// counts them; -1 when GBM does not know the modifier.
    pub(super) fn plane_count(&self, modifier: u64) -> i32 {
        // SAFETY: the device is live; the call only reads the format
        // tables of the driver.
        unsafe {
            gbm::gbm_device_get_format_modifier_plane_count(
                self.device.as_ptr(),
                crate::FORMAT_XRGB8888,
                modifier,
            )
        }
    }
}

impl Drop for GbmDevice {
    fn drop(&mut self) {
        // SAFETY: the device is live and owned by this value, and no
        // surface is left on it: each Gbm holds an Rc of its device.
        unsafe { gbm::gbm_device_destroy(self.device.as_ptr()) };
    }
}

impl Gbm {
    /// A surface of `width` by `height` on `device` with one of
    /// `modifiers` ([`crate::accepted_modifiers`]); GBM picks the one it
    /// ranks best. An empty list, or a list that GBM refuses, makes a
    /// linear surface through the usage flag.
    pub(super) fn new(
        device: Rc<GbmDevice>,
        width: u32,
        height: u32,
        modifiers: &[u64],
    ) -> Result<Gbm, KmsError> {
        let count = u32::try_from(modifiers.len()).map_err(|_| KmsError::Gbm {
            operation: "gbm_surface_create_with_modifiers",
            reason: format!("{} modifiers do not fit the u32 count", modifiers.len()),
        })?;
        let with_modifier = if modifiers.is_empty() {
            std::ptr::null_mut()
        } else {
            // SAFETY: the device is live; the modifier array holds `count`
            // entries and GBM copies what it keeps.
            unsafe {
                gbm::gbm_surface_create_with_modifiers(
                    device.device.as_ptr(),
                    width,
                    height,
                    crate::FORMAT_XRGB8888,
                    modifiers.as_ptr(),
                    count,
                )
            }
        };
        let (surface, linear_by, offered) = match NonNull::new(with_modifier) {
            Some(s) => (s, LinearBy::Modifier, modifiers.to_vec()),
            None => {
                // SAFETY: the device is live; the flags are valid usage
                // bits.
                let plain = unsafe {
                    gbm::gbm_surface_create(
                        device.device.as_ptr(),
                        width,
                        height,
                        crate::FORMAT_XRGB8888,
                        USE_SCANOUT | USE_RENDERING | USE_LINEAR,
                    )
                };
                let s = NonNull::new(plain).ok_or_else(|| KmsError::Gbm {
                    operation: "gbm_surface_create",
                    reason: std::io::Error::last_os_error().to_string(),
                })?;
                (s, LinearBy::UsageFlag, Vec::new())
            }
        };
        Ok(Gbm {
            surface,
            device,
            linear_by,
            offered,
        })
    }

    /// The device of the surface: a walk makes its surfaces on it.
    pub(super) fn device(&self) -> &Rc<GbmDevice> {
        &self.device
    }

    /// How the surface was made: with a modifier list or with the linear
    /// usage flag.
    pub(super) fn linear_by(&self) -> LinearBy {
        self.linear_by
    }

    /// The modifier list of the surface; empty for a surface made with the
    /// linear usage flag.
    pub(super) fn offered(&self) -> &[u64] {
        &self.offered
    }

    /// Locks the buffer that the last swap of the EGL surface finished.
    /// The caller calls it once after each swap.
    pub(super) fn lock_front(&self) -> Option<Bo> {
        // SAFETY: the surface is live. A null result (no swapped buffer)
        // is returned as None.
        NonNull::new(unsafe { gbm::gbm_surface_lock_front_buffer(self.surface.as_ptr()) }).map(Bo)
    }

    /// Gives a locked buffer back to the surface.
    pub(super) fn release(&self, bo: Bo) {
        // SAFETY: bo was locked on this surface (see the module comment)
        // and is consumed here, so it goes back once.
        unsafe { gbm::gbm_surface_release_buffer(self.surface.as_ptr(), bo.0.as_ptr()) };
    }

    /// The size, stride and GEM handle of a locked buffer.
    pub(super) fn info(&self, bo: &Bo) -> BoInfo {
        let p = bo.0.as_ptr();
        // SAFETY: bo is a locked buffer of this surface, so it is live. The
        // handle union of a DRM buffer holds a u32 GEM handle.
        unsafe {
            BoInfo {
                width: gbm::gbm_bo_get_width(p),
                height: gbm::gbm_bo_get_height(p),
                stride: gbm::gbm_bo_get_stride(p),
                handle: gbm::gbm_bo_get_handle(p).u32_,
            }
        }
    }

    /// The modifier of a locked buffer; `DRM_FORMAT_MOD_INVALID` when the
    /// layout is implicit.
    pub(super) fn modifier(&self, bo: &Bo) -> u64 {
        // SAFETY: bo is a locked buffer of this surface, so it is live.
        unsafe { gbm::gbm_bo_get_modifier(bo.0.as_ptr()) }
    }
}

impl Bo {
    /// A key that is the same for each lock of the same buffer.
    pub(super) fn key(&self) -> usize {
        self.0.as_ptr() as usize
    }
}

impl Drop for Gbm {
    fn drop(&mut self) {
        // SAFETY: the surface is live and owned by this value. Every Bo
        // went back to the surface first (the display releases them before
        // it lets a surface go), and the EGL surface on it is gone (the
        // renderer holds an Rc of this value until it destroys that EGL
        // surface). The device is live: this value holds an Rc of it.
        unsafe { gbm::gbm_surface_destroy(self.surface.as_ptr()) };
    }
}

// SAFETY: both pointers are live for as long as the Gbm value: it owns the
// surface and holds an Rc of the device. The renderer holds an Rc of the
// Gbm, so they outlive its EGL display and surface. The surface was made
// on this device with format XRGB8888.
unsafe impl GbmTarget for Gbm {
    fn gbm_device(&self) -> *mut c_void {
        self.device.device.as_ptr().cast()
    }

    fn gbm_surface(&self) -> *mut c_void {
        self.surface.as_ptr().cast()
    }
}
