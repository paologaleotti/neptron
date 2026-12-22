//! The DRM device and the choice of connector, CRTC and primary plane. It
//! only reads: nothing here changes the state of the display.

use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::linux::fs::MetadataExt as _;
use std::os::unix::fs::FileTypeExt as _;

use drm::control::{
    Device as ControlDevice, ResourceHandle, ResourceHandles, connector, crtc, plane, property,
};
use drm::{ClientCapability, Device, DriverCapability};

use super::KmsError;
use crate::connector::{DISPLAYPORT_TYPE, DVI_I_TYPE};
use crate::tv::TvModeProperty;
use crate::{ConnectorClass, ConnectorFacts, DRM_MAJOR, choose, is_drm_node};

/// An open DRM device. It owns its descriptor.
pub(super) struct Card(OwnedFd);

impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl Device for Card {}
impl ControlDevice for Card {}

/// `DRM_PLANE_TYPE_PRIMARY`
const PLANE_TYPE_PRIMARY: u64 = 1;

impl Card {
    /// Checks that `fd` is a DRM device node and turns on the atomic API.
    pub(super) fn new(fd: OwnedFd, writeback: bool) -> Result<Card, KmsError> {
        let file = std::fs::File::from(fd);
        let meta = file
            .metadata()
            .map_err(KmsError::io("read the descriptor"))?;
        if !is_drm_node(meta.file_type().is_char_device(), meta.st_rdev()) {
            return Err(KmsError::NotDrm {
                reason: format!("not a character device of major {DRM_MAJOR}"),
            });
        }
        let card = Card(OwnedFd::from(file));
        card.set_client_capability(ClientCapability::UniversalPlanes, true)
            .map_err(KmsError::io("turn on universal planes"))?;
        card.set_client_capability(ClientCapability::Atomic, true)
            .map_err(KmsError::io("turn on the atomic API"))?;
        if writeback {
            card.set_client_capability(ClientCapability::WritebackConnectors, true)
                .map_err(KmsError::io("turn on writeback connectors"))?;
        }
        Ok(card)
    }

    /// A card on `fd`, a duplicate of the descriptor of a card that
    /// [`Card::new`] checked: the open file is the same, so its client
    /// capabilities are set already.
    pub(super) fn shared(fd: OwnedFd) -> Card {
        Card(fd)
    }

    /// A second descriptor on the same open file description.
    pub(super) fn duplicate(&self) -> Result<OwnedFd, KmsError> {
        self.0
            .try_clone()
            .map_err(KmsError::io("duplicate the descriptor"))
    }

    /// True when the driver takes a modifier in `ADDFB2`
    /// (`DRM_CAP_ADDFB2_MODIFIERS`). A failed read is false: the buffers
    /// then stay linear.
    pub(super) fn addfb2_modifiers(&self) -> bool {
        self.get_driver_capability(DriverCapability::AddFB2Modifiers)
            .is_ok_and(|value| value != 0)
    }

    /// The bytes of the property blob `id`.
    pub(super) fn blob(&self, id: u64) -> Result<Vec<u8>, KmsError> {
        self.get_property_blob(id)
            .map_err(KmsError::io("read a property blob"))
    }

    /// The driver name, such as `i915` or `vkms`.
    pub(super) fn driver_name(&self) -> String {
        self.get_driver().map_or_else(
            |e| format!("unknown ({e})"),
            |d| d.name().to_string_lossy().into_owned(),
        )
    }

    pub(super) fn properties<H: ResourceHandle>(
        &self,
        handle: H,
    ) -> Result<Vec<(String, u32, u64)>, KmsError> {
        let set = self
            .get_properties(handle)
            .map_err(KmsError::io("read the properties of a DRM object"))?;
        let (ids, values) = set.as_props_and_values();
        let mut out = Vec::with_capacity(ids.len());
        for (&id, &value) in ids.iter().zip(values) {
            let info = self
                .get_property(id)
                .map_err(KmsError::io("read a property description"))?;
            out.push((
                info.name().to_string_lossy().into_owned(),
                u32::from(id),
                value,
            ));
        }
        Ok(out)
    }
}

/// The objects the display drives, by kernel id, and their property ids.
#[derive(Debug, Clone)]
pub(super) struct Objects {
    pub connector: u32,
    pub connector_name: String,
    /// The class of the connector, as the choice saw it.
    pub class: ConnectorClass,
    /// The `subconnector` property of the connector, by its enum name.
    pub subconnector: Option<String>,
    /// The connector's `TV mode` property, when it has one.
    pub tv_mode: Option<TvModeProperty>,
    pub crtc: u32,
    pub plane: u32,
    /// The blob id of the plane's `IN_FORMATS` property, when it has one,
    /// or why the plane properties could not be read for it. Only the
    /// offer of layouts needs it, so a failed read fails no open.
    pub in_formats: Result<Option<u64>, String>,
    pub props: Props,
    pub writeback: Option<Writeback>,
}

/// The atomic property ids the display sets.
#[derive(Debug, Clone, Copy)]
pub(super) struct Props {
    pub connector_crtc_id: u32,
    /// The connector's margin properties, in [`MARGIN_PROPS`] order, each
    /// when it has it.
    pub margins: [Option<u32>; MARGIN_PROPS.len()],
    pub crtc_mode_id: u32,
    pub crtc_active: u32,
    /// In [`PLANE_PROPS`] order.
    pub plane: [u32; PLANE_PROPS.len()],
}

/// A writeback connector and its property ids.
#[derive(Debug, Clone, Copy)]
pub(super) struct Writeback {
    pub connector: u32,
    pub crtc_id: u32,
    pub fb_id: u32,
    pub out_fence_ptr: u32,
}

/// The plane properties, in the order of [`Props::plane`].
pub(super) const PLANE_PROPS: [&str; 10] = [
    "FB_ID", "CRTC_ID", "SRC_X", "SRC_Y", "SRC_W", "SRC_H", "CRTC_X", "CRTC_Y", "CRTC_W", "CRTC_H",
];
/// The margin properties of a TV connector, in the order of
/// [`Props::margins`].
pub(super) const MARGIN_PROPS: [&str; 4] =
    ["left margin", "right margin", "top margin", "bottom margin"];
/// The name of the connector property that sets the TV standard. The
/// legacy property `mode` of some drivers is not read.
const TV_MODE: &str = "TV mode";
/// The plane property whose blob lists the formats and the modifiers
/// that the plane scans out.
const IN_FORMATS: &str = "IN_FORMATS";
/// Index of `FB_ID` in [`PLANE_PROPS`].
pub(super) const PLANE_FB_ID: usize = 0;
/// Index of `CRTC_ID` in [`PLANE_PROPS`].
pub(super) const PLANE_CRTC_ID: usize = 1;

/// Chooses the connector with [`choose`](crate::connector::choose), then
/// its CRTC and its primary plane.
pub(super) fn select(
    card: &Card,
    named: Option<&str>,
    crt: bool,
    writeback: bool,
) -> Result<Objects, KmsError> {
    let res = card
        .resource_handles()
        .map_err(KmsError::io("read the DRM resources"))?;
    let mut infos = Vec::new();
    let mut facts = Vec::new();
    for &handle in res.connectors() {
        let info = card
            .get_connector(handle, true)
            .map_err(KmsError::io("probe a connector"))?;
        let blob = card
            .properties(handle)?
            .iter()
            .find(|(name, _, value)| name == "EDID" && *value != 0)
            .map(|(_, _, value)| *value);
        let has_edid = blob.is_some();
        let kernel_type = u32::from(info.interface());
        // DVI-I and DisplayPort can end in a DAC, so they need the
        // subconnector. Every connector needs the EDID: an analog EDID
        // behind a digital connector is a converter. A DVI-I blob that
        // cannot be read leaves it analog, the class that needs a name with
        // no EDID.
        let sub = if matches!(kernel_type, DVI_I_TYPE | DISPLAYPORT_TYPE) {
            subconnector(card, handle)
        } else {
            None
        };
        let edid = blob.and_then(|id| card.get_property_blob(id).ok());
        facts.push(ConnectorFacts {
            name: format!("{}-{}", info.interface().as_str(), info.interface_id()),
            class: ConnectorClass::of_connector(kernel_type, sub.as_deref(), edid.as_deref()),
            connected: info.state() == connector::State::Connected,
            has_edid,
        });
        infos.push(info);
    }
    let index = choose(&facts, named, crt)?;
    let info = &infos[index];
    let name = facts[index].name.clone();
    let crtc = pick_crtc(card, &res, info, &infos, &name)?;
    for (other, other_facts) in infos.iter().zip(&facts) {
        if other.handle() != info.handle()
            && other_facts.class != ConnectorClass::Writeback
            && current_crtc(card, other)? == Some(crtc)
        {
            return Err(KmsError::SharedCrtc {
                connector: name,
                other: other_facts.name.clone(),
            });
        }
    }
    let plane = primary_plane(card, &res, crtc)?;
    let writeback = if writeback {
        let wb = infos
            .iter()
            .zip(&facts)
            .find(|(_, f)| f.class == ConnectorClass::Writeback)
            .ok_or(KmsError::NoWriteback)?;
        let handle = wb.0.handle();
        Some(Writeback {
            connector: handle.into(),
            crtc_id: prop(card, handle, "writeback connector", "CRTC_ID")?,
            fb_id: prop(card, handle, "writeback connector", "WRITEBACK_FB_ID")?,
            out_fence_ptr: prop(
                card,
                handle,
                "writeback connector",
                "WRITEBACK_OUT_FENCE_PTR",
            )?,
        })
    } else {
        None
    };
    let (tv_mode, margins) = tv_props(card, info.handle())?;
    let in_formats = card
        .properties(plane)
        .map(|props| {
            props
                .into_iter()
                .find(|(name, _, value)| name == IN_FORMATS && *value != 0)
                .map(|(_, _, value)| value)
        })
        .map_err(|e| e.to_string());
    let mut plane_props = [0; PLANE_PROPS.len()];
    for (slot, name) in plane_props.iter_mut().zip(PLANE_PROPS) {
        *slot = prop(card, plane, "plane", name)?;
    }
    Ok(Objects {
        connector: info.handle().into(),
        connector_name: name,
        class: facts[index].class,
        subconnector: subconnector(card, info.handle()),
        tv_mode,
        crtc: crtc.into(),
        plane: plane.into(),
        in_formats,
        props: Props {
            connector_crtc_id: prop(card, info.handle(), "connector", "CRTC_ID")?,
            margins,
            crtc_mode_id: prop(card, crtc, "CRTC", "MODE_ID")?,
            crtc_active: prop(card, crtc, "CRTC", "ACTIVE")?,
            plane: plane_props,
        },
        writeback,
    })
}

/// The enum name of the `subconnector` property: the downstream port type
/// of a DisplayPort connector (`VGA` behind a DAC) or the signal of a DVI-I
/// connector. `None` when the connector has no such property or a read
/// fails: the property is a hint for the caller's class, and the EDID
/// still decides without it.
fn subconnector(card: &Card, handle: connector::Handle) -> Option<String> {
    let set = card.get_properties(handle).ok()?;
    let (ids, values) = set.as_props_and_values();
    ids.iter().zip(values).find_map(|(&id, &value)| {
        let info = card.get_property(id).ok()?;
        if info.name().to_bytes() != SUBCONNECTOR.as_bytes() {
            return None;
        }
        let property::ValueType::Enum(names) = info.value_type() else {
            return None;
        };
        names
            .get_value_from_raw_value(value)
            .map(|v| v.name().to_string_lossy().into_owned())
    })
}

/// The name of the connector property that gives the downstream port type.
const SUBCONNECTOR: &str = "subconnector";

/// The `TV mode` property of the connector with its enum values, and the
/// ids of its margin properties. A read that fails is an error, not "no
/// property": without the property a mode with no standard would pass.
/// A `TV mode` property that is not an enum has no value, so every mode
/// is refused on it.
fn tv_props(
    card: &Card,
    handle: connector::Handle,
) -> Result<(Option<TvModeProperty>, [Option<u32>; MARGIN_PROPS.len()]), KmsError> {
    let set = card
        .get_properties(handle)
        .map_err(KmsError::io("read the properties of a DRM object"))?;
    let (ids, _) = set.as_props_and_values();
    let mut tv_mode = None;
    let mut margins = [None; MARGIN_PROPS.len()];
    for &id in ids {
        let info = card
            .get_property(id)
            .map_err(KmsError::io("read a property description"))?;
        let name = info.name().to_bytes();
        if name == TV_MODE.as_bytes() {
            let values = match info.value_type() {
                property::ValueType::Enum(e) => e
                    .values()
                    .1
                    .iter()
                    .map(|v| (v.value(), v.name().to_string_lossy().into_owned()))
                    .collect(),
                _ => Vec::new(),
            };
            tv_mode = Some(TvModeProperty {
                prop: u32::from(id),
                values,
            });
        } else if let Some(slot) = MARGIN_PROPS.iter().position(|m| m.as_bytes() == name) {
            margins[slot] = Some(u32::from(id));
        }
    }
    Ok((tv_mode, margins))
}

fn current_crtc(card: &Card, info: &connector::Info) -> Result<Option<crtc::Handle>, KmsError> {
    let Some(enc) = info.current_encoder() else {
        return Ok(None);
    };
    Ok(card
        .get_encoder(enc)
        .map_err(KmsError::io("read an encoder"))?
        .crtc())
}

/// The CRTC the connector uses now, or else a CRTC that no connector uses
/// and that one of the connector's encoders can drive.
fn pick_crtc(
    card: &Card,
    res: &ResourceHandles,
    info: &connector::Info,
    all: &[connector::Info],
    name: &str,
) -> Result<crtc::Handle, KmsError> {
    if let Some(crtc) = current_crtc(card, info)? {
        return Ok(crtc);
    }
    let mut busy = Vec::new();
    for other in all {
        if let Some(c) = current_crtc(card, other)? {
            busy.push(c);
        }
    }
    for &enc in info.encoders() {
        let e = card
            .get_encoder(enc)
            .map_err(KmsError::io("read an encoder"))?;
        if let Some(crtc) = res
            .filter_crtcs(e.possible_crtcs())
            .into_iter()
            .find(|c| !busy.contains(c))
        {
            return Ok(crtc);
        }
    }
    Err(KmsError::NoCrtc {
        connector: name.to_owned(),
    })
}

/// The primary plane on the CRTC, or else a primary plane that can feed it
/// and feeds no CRTC now.
fn primary_plane(
    card: &Card,
    res: &ResourceHandles,
    crtc: crtc::Handle,
) -> Result<plane::Handle, KmsError> {
    let mut free = None;
    for p in card
        .plane_handles()
        .map_err(KmsError::io("list the planes"))?
    {
        let info = card.get_plane(p).map_err(KmsError::io("read a plane"))?;
        if !res.filter_crtcs(info.possible_crtcs()).contains(&crtc) {
            continue;
        }
        let primary = card
            .properties(p)?
            .iter()
            .any(|(name, _, value)| name == "type" && *value == PLANE_TYPE_PRIMARY);
        if !primary {
            continue;
        }
        match info.crtc() {
            Some(c) if c == crtc => return Ok(p),
            Some(_) => {}
            None => {
                free.get_or_insert(p);
            }
        }
    }
    free.ok_or(KmsError::NoPrimaryPlane { crtc: crtc.into() })
}

fn prop<H: ResourceHandle>(
    card: &Card,
    handle: H,
    object: &'static str,
    name: &'static str,
) -> Result<u32, KmsError> {
    card.properties(handle)?
        .into_iter()
        .find(|(n, _, _)| n == name)
        .map(|(_, id, _)| id)
        .ok_or(KmsError::MissingProperty { object, name })
}
