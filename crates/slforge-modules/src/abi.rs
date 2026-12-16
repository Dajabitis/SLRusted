//! Compact in-process ABI for direct service calls. Not JSON, not RPC.
use crate::{Contract, ServiceError};

#[derive(Default)]
pub struct Writer(Vec<u8>);

impl Writer {
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
    pub fn bool(&mut self, value: bool) {
        self.0.push(u8::from(value));
    }
    pub fn i32(&mut self, value: i32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    pub fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    pub fn i64(&mut self, value: i64) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    pub fn f32(&mut self, value: f32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    pub fn f64(&mut self, value: f64) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    pub fn string(&mut self, value: &str) -> Result<(), ServiceError> {
        let bytes = value.as_bytes();
        let len = u32::try_from(bytes.len())
            .map_err(|_| ServiceError::new("invalid_argument", "string too large"))?;
        self.u32(len);
        self.0.extend_from_slice(bytes);
        Ok(())
    }
    pub fn bytes_mut_extend(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }
}

pub struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }
    pub fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }
    pub fn finish(&self) -> Result<(), ServiceError> {
        if self.pos == self.bytes.len() {
            Ok(())
        } else {
            Err(ServiceError::new("invalid_argument", "trailing ABI bytes"))
        }
    }
    fn take(&mut self, len: usize) -> Result<&'a [u8], ServiceError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| ServiceError::new("invalid_argument", "ABI overflow"))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| ServiceError::new("invalid_argument", "unexpected end of ABI"))?;
        self.pos = end;
        Ok(slice)
    }
    pub fn u8(&mut self) -> Result<u8, ServiceError> {
        Ok(self.take(1)?[0])
    }
    pub fn bool(&mut self) -> Result<bool, ServiceError> {
        match self.take(1)?[0] {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(ServiceError::new("invalid_argument", "invalid bool")),
        }
    }
    pub fn i32(&mut self) -> Result<i32, ServiceError> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> Result<u32, ServiceError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn i64(&mut self) -> Result<i64, ServiceError> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn f32(&mut self) -> Result<f32, ServiceError> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn f64(&mut self) -> Result<f64, ServiceError> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn string(&mut self) -> Result<String, ServiceError> {
        let len = self.u32()? as usize;
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec())
            .map_err(|_| ServiceError::new("invalid_argument", "invalid UTF-8"))
    }
}

pub fn checked_type(value: &str, contract: &Contract) -> bool {
    if ["long", "int", "uint", "double", "float", "bool", "string"].contains(&value) {
        return true;
    }
    if let Some(inner) = value
        .strip_prefix("IReadOnlyList<")
        .and_then(|s| s.strip_suffix('>'))
    {
        return checked_type(inner, contract);
    }
    contract.dtos.iter().any(|dto| dto.name == value)
        || contract.enums.iter().any(|item| item.name == value)
}

#[cfg(test)]
mod tests {
    use super::{Reader, Writer};

    #[test]
    fn unsigned_counts_preserve_all_bits_in_four_byte_fields() {
        // Independent little-endian fixture, also used in the managed wrapper test.
        let wire = [
            255, 255, 255, 255, 0, 0, 0, 128, 2, 0, 0, 0, 0, 0, 0, 0, 255, 255, 255, 255,
        ];
        let values = [u32::MAX, 0x8000_0000, 2, 0, u32::MAX];
        let mut writer = Writer::default();
        for value in values {
            writer.u32(value);
        }
        assert_eq!(writer.bytes(), wire);
        let mut reader = Reader::new(&wire);
        for value in values {
            assert_eq!(reader.u32().unwrap(), value);
        }
        reader.finish().unwrap();
    }
}
