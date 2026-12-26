//! The layout of the 16-byte device ID of a console.
//!
//! The reply to request 0x19003 of service 0x19000 holds the ID
//! [PS3DEVWIKI-AIM s:0x19003_-_Get_Device_ID].
//!
//! The ID starts with two zero bytes.
//!
//! Facts: `topic:lv1.identity.device_id_layout`.

/// The offset of the company, a big-endian halfword
/// [PS3DEVWIKI-IDPS s:Structure].
pub const DEVICE_ID_COMPANY_OFFSET: usize = 2;

/// The company of a console of Sony Computer Entertainment
/// [PS3DEVWIKI-IDPS s:Structure].
pub const DEVICE_ID_COMPANY_SCE: u16 = 1;

/// The offset of the product code, a big-endian halfword
/// [PS3DEVWIKI-IDPS s:Structure].
pub const DEVICE_ID_PRODUCT_CODE_OFFSET: usize = 4;

/// The offset of the product sub code, a big-endian halfword
/// [PS3DEVWIKI-IDPS s:Structure].
pub const DEVICE_ID_PRODUCT_SUB_CODE_OFFSET: usize = 6;

/// The offset of the bytes that differ on each console
/// [PS3DEVWIKI-IDPS s:IDPS_second_half].
pub const DEVICE_ID_UNIQUE_OFFSET: usize = 8;

/// The count of the bytes that differ on each console
/// [PS3DEVWIKI-IDPS s:IDPS_second_half].
pub const DEVICE_ID_UNIQUE_BYTES: usize = 8;
