use crate::hex::Hex;

/// SplitMix64 的混合函式。
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 由種子與「誰在何時攻擊」直接算出 0..count 的亂數。
/// 沒有內部狀態，所以結果和計算的先後順序無關。
pub(crate) fn keyed(seed: u64, keys: [u64; 3], count: u64) -> u64 {
    let h = keys.iter().fold(mix(seed), |h, &k| mix(h ^ k));
    ((h >> 32) * count) >> 32
}

/// FNV-1a 64 位元，一律以小端序輸入，跨平台結果相同。
pub(crate) struct Fnv(u64);

impl Fnv {
    pub fn new() -> Self {
        Fnv(0xCBF2_9CE4_8422_2325)
    }

    pub fn byte(&mut self, b: u8) {
        self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3);
    }

    pub fn u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.byte(b);
        }
    }

    pub fn hex(&mut self, h: Hex) {
        for b in h.q.to_le_bytes().into_iter().chain(h.r.to_le_bytes()) {
            self.byte(b);
        }
    }

    pub fn finish(&self) -> u64 {
        self.0
    }
}
