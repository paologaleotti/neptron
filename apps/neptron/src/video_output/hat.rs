use std::io::Read;
use std::path::{Path, PathBuf};

/// The HAT that the firmware found, from the `/hat` node that it fills
/// from the EEPROM of the HAT and deletes when there is none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Hat {
    /// No `/hat` node, or one with no `product` and no `uuid`.
    #[default]
    None,
    /// A Recalbox RGB Dual.
    RgbDual,
    /// A Recalbox RGB Dual 2, which needs GPIO 0, 1 and 26 and an I2S
    /// codec: NEPTRON drives no board with it.
    RgbDual2,
    /// Another HAT, with its `uuid` (empty when the node has none).
    Other(String),
    /// A `product` or a `uuid` that is there and cannot be read, when the
    /// other property does not name an RGB Dual 2 or an RGB Dual, with the
    /// path and the error. The HAT can be an RGB Dual, so only the RGB Dual
    /// is allowed.
    Unreadable(String),
}

/// The start of the `product` string of an RGB Dual 2, checked before
/// [`RGB_DUAL_PRODUCT`], which it starts with. Not read from a real
/// EEPROM: the checklist records it.
pub const RGB_DUAL_2_PRODUCT: &str = "Recalbox RGB Dual 2";

/// The start of the `product` string of an RGB Dual, as the script of
/// Recalbox matches it.
pub const RGB_DUAL_PRODUCT: &str = "Recalbox RGB Dual";

/// The `uuid` of the RGB Dual in the HAT map of the firmware.
pub const RGB_DUAL_UUID: &str = "1c955808-681f-4bbc-a2ef-b7ea47cd388e";

/// The folder of the HAT node under the device tree.
pub const HAT_FOLDER: &str = "hat";

/// The most bytes of a property of the HAT node that the read takes. The
/// HAT format holds each string in at most 255 bytes.
pub const HAT_PROPERTY_LIMIT_BYTES: u64 = 256;

impl Hat {
    /// The HAT of the properties `product` and `uuid` of the `/hat` node,
    /// as their bytes, each a string with a final NUL byte. `None` stands
    /// for a property that the node does not have. The product is matched
    /// at its start and the uuid whole, both with ASCII case ignored.
    pub fn of(product: Option<&[u8]>, uuid: Option<&[u8]>) -> Self {
        let product = product.map(property_text);
        let uuid = uuid.map(property_text);
        let starts = |name: &str| {
            product.as_deref().is_some_and(|p| {
                p.get(..name.len())
                    .is_some_and(|start| start.eq_ignore_ascii_case(name))
            })
        };
        if starts(RGB_DUAL_2_PRODUCT) {
            return Self::RgbDual2;
        }
        if starts(RGB_DUAL_PRODUCT)
            || uuid
                .as_deref()
                .is_some_and(|u| u.eq_ignore_ascii_case(RGB_DUAL_UUID))
        {
            return Self::RgbDual;
        }
        match (product, uuid) {
            (None, None) => Self::None,
            (_, uuid) => Self::Other(uuid.unwrap_or_default()),
        }
    }

    /// The HAT of the device tree at `device_tree` (`/proc/device-tree`).
    /// A property that is not there is missing. A property that is there
    /// and cannot be read gives [`Hat::Unreadable`] with its path and its
    /// error, for the log, unless the other property names an RGB Dual 2
    /// or an RGB Dual.
    pub fn read(device_tree: &Path) -> Self {
        let folder = device_tree.join(HAT_FOLDER);
        let read = |name: &str| read_property(&folder.join(name));
        match (read("product"), read("uuid")) {
            (Ok(product), Ok(uuid)) => Self::of(product.as_deref(), uuid.as_deref()),
            (Ok(product), Err(e)) => Self::of_part(Self::of(product.as_deref(), None), &e),
            (Err(e), Ok(uuid)) => Self::of_part(Self::of(None, uuid.as_deref()), &e),
            (Err(e), Err(_)) => Self::Unreadable(e.to_string()),
        }
    }

    /// The HAT of a node with one property that cannot be read: `read`,
    /// what the other property gives, when it names an RGB Dual 2 or an
    /// RGB Dual. Else the HAT can be an RGB Dual, so it is
    /// [`Hat::Unreadable`] with the error `e`.
    fn of_part(read: Self, e: &PropertyError) -> Self {
        match read {
            Self::RgbDual2 | Self::RgbDual => read,
            Self::None | Self::Other(_) | Self::Unreadable(_) => Self::Unreadable(e.to_string()),
        }
    }
}

/// The text of a string property: the bytes before the first NUL, with
/// any byte that is not UTF-8 replaced.
fn property_text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// Why a property of the HAT node cannot be read.
#[derive(Debug, thiserror::Error)]
enum PropertyError {
    /// The open or the read failed.
    #[error("cannot read {}: {source}", path.display())]
    Read {
        /// The property file.
        path: PathBuf,
        /// The error of the open or the read.
        #[source]
        source: std::io::Error,
    },
}

/// At most [`HAT_PROPERTY_LIMIT_BYTES`] of the property at `path`, or
/// `None` when it is not there.
///
/// # Errors
///
/// [`PropertyError::Read`] with the path.
fn read_property(path: &Path) -> Result<Option<Vec<u8>>, PropertyError> {
    let failed = |source: std::io::Error| PropertyError::Read {
        path: path.to_owned(),
        source,
    };
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(failed(e)),
    };
    let mut bytes = Vec::new();
    file.take(HAT_PROPERTY_LIMIT_BYTES)
        .read_to_end(&mut bytes)
        .map_err(failed)?;
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests;
