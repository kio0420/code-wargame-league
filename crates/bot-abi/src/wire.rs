use alloc::vec::Vec;

use game_core::{Hex, Kind};

use crate::ABI_VERSION;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Message {
    Init = 1,
    Force = 2,
    Turn = 3,
    Orders = 4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// 開頭不是 `CWL`。
    BadMagic,
    UnsupportedVersion(u8),
    UnexpectedMessage(u8),
    /// 保留欄位不是 0。
    ReservedNotZero,
    /// 資料在讀完前就結束。
    Truncated,
    /// 讀完後還有多餘的資料。
    TrailingBytes,
    UnknownKind(u8),
    UnknownCommand(u8),
    /// 其他欄位的值不在允許範圍內。
    BadValue,
}

const MAGIC: [u8; 3] = *b"CWL";

pub(crate) struct Writer(Vec<u8>);

impl Writer {
    pub fn new(message: Message) -> Self {
        let mut w = Writer(Vec::new());
        w.0.extend(MAGIC);
        w.u8(ABI_VERSION);
        w.u8(message as u8);
        w.0.extend([0; 3]);
        w
    }

    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }

    pub fn u16(&mut self, v: u16) {
        self.0.extend(v.to_le_bytes());
    }

    pub fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }

    pub fn u64(&mut self, v: u64) {
        self.0.extend(v.to_le_bytes());
    }

    pub fn count(&mut self, n: usize) {
        self.u16(u16::try_from(n).expect("清單長度在格式上限內"));
    }

    /// 座標寫成欄、列各一個位元組。地圖外的座標寫成 255，解碼後仍在地圖外。
    pub fn cell(&mut self, h: Hex) {
        let col = i32::from(h.q) + i32::from(h.r.div_euclid(2));
        let byte = |v: i32| u8::try_from(v).unwrap_or(u8::MAX);
        self.u8(byte(col));
        self.u8(byte(i32::from(h.r)));
    }

    pub fn finish(self) -> Vec<u8> {
        self.0
    }
}

pub(crate) struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8], message: Message) -> Result<Self, DecodeError> {
        let mut r = Reader(bytes);
        if r.take::<3>()? != MAGIC {
            return Err(DecodeError::BadMagic);
        }
        match r.u8()? {
            ABI_VERSION => {}
            other => return Err(DecodeError::UnsupportedVersion(other)),
        }
        let found = r.u8()?;
        if found != message as u8 {
            return Err(DecodeError::UnexpectedMessage(found));
        }
        if r.take::<3>()? != [0; 3] {
            return Err(DecodeError::ReservedNotZero);
        }
        Ok(r)
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let (head, rest) = self
            .0
            .split_first_chunk::<N>()
            .ok_or(DecodeError::Truncated)?;
        self.0 = rest;
        Ok(*head)
    }

    pub fn u8(&mut self) -> Result<u8, DecodeError> {
        self.take::<1>().map(|[b]| b)
    }

    pub fn u16(&mut self) -> Result<u16, DecodeError> {
        self.take().map(u16::from_le_bytes)
    }

    pub fn u32(&mut self) -> Result<u32, DecodeError> {
        self.take().map(u32::from_le_bytes)
    }

    pub fn u64(&mut self) -> Result<u64, DecodeError> {
        self.take().map(u64::from_le_bytes)
    }

    pub fn flag(&mut self) -> Result<bool, DecodeError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(DecodeError::BadValue),
        }
    }

    pub fn kind(&mut self) -> Result<Kind, DecodeError> {
        let code = self.u8()?;
        Kind::ALL
            .into_iter()
            .find(|&k| k as u8 == code)
            .ok_or(DecodeError::UnknownKind(code))
    }

    pub fn cell(&mut self) -> Result<Hex, DecodeError> {
        let [col, row] = self.take()?;
        Ok(Hex::from_offset(col, row))
    }

    /// 讀取 `count` 個項目。遇到第一個錯誤就停止，因此不會照宣稱的數量配置記憶體。
    pub fn list<T>(
        &mut self,
        count: usize,
        mut item: impl FnMut(&mut Self) -> Result<T, DecodeError>,
    ) -> Result<Vec<T>, DecodeError> {
        let mut items = Vec::new();
        for _ in 0..count {
            items.push(item(self)?);
        }
        Ok(items)
    }

    pub fn finish(self) -> Result<(), DecodeError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(DecodeError::TrailingBytes)
        }
    }
}
