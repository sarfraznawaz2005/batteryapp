//! A GUID that is stored in JSON the way .NET does: lower case, with dashes.
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use windows_sys::core::GUID;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Guid(pub u128);

impl Guid {
    pub fn to_win(self) -> GUID {
        GUID::from_u128(self.0)
    }

    pub fn from_win(g: &GUID) -> Self {
        let head = (g.data1 as u128) << 96 | (g.data2 as u128) << 80 | (g.data3 as u128) << 64;
        Guid(head | u64::from_be_bytes(g.data4) as u128)
    }

    /// Accepts only the 36-character form, as System.Text.Json does.
    pub fn parse(s: &str) -> Option<Self> {
        let b = s.as_bytes();
        if b.len() != 36 {
            return None;
        }
        let mut value = 0u128;
        for (i, &c) in b.iter().enumerate() {
            if matches!(i, 8 | 13 | 18 | 23) {
                if c != b'-' {
                    return None;
                }
            } else {
                value = value << 4 | (c as char).to_digit(16)? as u128;
            }
        }
        Some(Guid(value))
    }
}

impl std::fmt::Display for Guid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let h = format!("{:032x}", self.0);
        write!(
            f,
            "{}-{}-{}-{}-{}",
            &h[..8],
            &h[8..12],
            &h[12..16],
            &h[16..20],
            &h[20..]
        )
    }
}

impl Serialize for Guid {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Guid {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Guid::parse(&String::deserialize(d)?).ok_or_else(|| D::Error::custom("not a GUID"))
    }
}
