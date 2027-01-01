//! Offline model of the two signed C6 RX IQ correction fields at 0x600A0450.
//! No MMIO, calibration, enable changes, defaults or board-specific coefficients.
//! Values are raw codes. The units and optimal settings are not inferred.
pub const FIELDS: u32 = 0x1fff_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Correction {
    narrow: i8,
    wide: i8,
}

impl Correction {
    /// Symmetric limits observed at the two RX coefficient setters.
    pub fn bounded(narrow: i32, wide: i32) -> Self {
        Self {
            narrow: narrow.clamp(-31, 31) as i8,
            wide: wide.clamp(-63, 63) as i8,
        }
    }

    /// The most negative encodings are outside the setter's range.
    /// Keep them distinguishable from a valid, saturated correction.
    pub fn decode(word: u32) -> Option<Self> {
        let narrow = ((word << 10) as i32 >> 26) as i8;
        let wide = ((word << 3) as i32 >> 25) as i8;
        (narrow != -32 && wide != -64).then_some(Self { narrow, wide })
    }

    /// Model two sequential observations. Each residual belongs to the
    /// previously bounded setting. The hardware measurement is not emulated.
    /// Return both settings so an offline trace can check the intermediate one.
    pub fn from_residuals(residuals: [[u8; 2]; 2]) -> [Self; 2] {
        let mut current = Self::bounded(0, 0);
        residuals.map(|[a, b]| {
            let narrow = current.narrow.wrapping_add(a as i8);
            let wide = current.wide.wrapping_sub(b as i8);
            current = Self::bounded(i32::from(narrow), i32::from(wide));
            current
        })
    }

    pub fn codes(self) -> [i8; 2] {
        [self.narrow, self.wide]
    }

    /// Model only the RX coefficient fields. Preserve the low half (including
    /// TX) and the three high control bits, regardless of their meaning.
    pub fn merge(self, previous: u32) -> u32 {
        (previous & !FIELDS) | ((self.narrow as u32 & 63) << 16) | ((self.wide as u32 & 127) << 22)
    }
}
