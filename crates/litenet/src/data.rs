//! `LiteNetLib.Utils.NetDataWriter` / `NetDataReader`: little-endian primitives, strings as
//! `u16 (byte length + 1)` followed by UTF-8 (0 for empty), byte arrays as `u16 length` + bytes.

/// Builds payloads the way `NetDataWriter` does.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataWriter {
    data: Vec<u8>,
}

impl DataWriter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    pub fn put_u8(&mut self, v: u8) -> &mut Self {
        self.data.push(v);
        self
    }

    pub fn put_bool(&mut self, v: bool) -> &mut Self {
        self.put_u8(v as u8)
    }

    pub fn put_u16(&mut self, v: u16) -> &mut Self {
        self.data.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn put_i32(&mut self, v: i32) -> &mut Self {
        self.data.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn put_i64(&mut self, v: i64) -> &mut Self {
        self.data.extend_from_slice(&v.to_le_bytes());
        self
    }

    /// `Put(string)`: empty strings are a bare `0u16`.
    pub fn put_string(&mut self, v: &str) -> &mut Self {
        if v.is_empty() {
            return self.put_u16(0);
        }
        self.put_u16((v.len() + 1) as u16);
        self.data.extend_from_slice(v.as_bytes());
        self
    }

    /// `PutBytesWithLength`.
    pub fn put_bytes_with_length(&mut self, v: &[u8]) -> &mut Self {
        self.put_u16(v.len() as u16);
        self.data.extend_from_slice(v);
        self
    }

    /// Raw bytes without a length (`Put(byte[], offset, length)`).
    pub fn put_raw(&mut self, v: &[u8]) -> &mut Self {
        self.data.extend_from_slice(v);
        self
    }
}

/// The reader ran past the end, or a string was not valid UTF-8 (the game's decoder throws).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("malformed data")]
pub struct Malformed;

/// Reads payloads like `NetDataReader`. `try_get_*` mirror the `TryGet*` methods (they return
/// `None` without consuming when there is not enough data); `get_*` mirror the throwing `Get*`.
#[derive(Clone, Debug)]
pub struct DataReader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> DataReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn available(&self) -> usize {
        self.data.len() - self.position
    }

    pub fn remaining(&self) -> &'a [u8] {
        &self.data[self.position..]
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], Malformed> {
        if self.available() < n {
            return Err(Malformed);
        }
        let s = &self.data[self.position..self.position + n];
        self.position += n;
        Ok(s)
    }

    fn peek_u16(&self) -> Option<u16> {
        (self.available() >= 2)
            .then(|| u16::from_le_bytes([self.data[self.position], self.data[self.position + 1]]))
    }

    pub fn get_u8(&mut self) -> Result<u8, Malformed> {
        Ok(self.take(1)?[0])
    }

    /// `GetBool`: only 1 is true.
    pub fn get_bool(&mut self) -> Result<bool, Malformed> {
        Ok(self.get_u8()? == 1)
    }

    pub fn get_u16(&mut self) -> Result<u16, Malformed> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    pub fn get_i32(&mut self) -> Result<i32, Malformed> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub fn get_i64(&mut self) -> Result<i64, Malformed> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    pub fn get_string(&mut self) -> Result<String, Malformed> {
        let len = self.get_u16()?;
        if len == 0 {
            return Ok(String::new());
        }
        let bytes = self.take(len as usize - 1)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| Malformed)
    }

    pub fn get_bytes_with_length(&mut self) -> Result<Vec<u8>, Malformed> {
        let len = self.get_u16()?;
        Ok(self.take(len as usize)?.to_vec())
    }

    pub fn try_get_u8(&mut self) -> Option<u8> {
        self.get_u8().ok()
    }

    pub fn try_get_bool(&mut self) -> Option<bool> {
        self.get_bool().ok()
    }

    pub fn try_get_i32(&mut self) -> Option<i32> {
        (self.available() >= 4).then(|| self.get_i32().unwrap())
    }

    pub fn try_get_i64(&mut self) -> Option<i64> {
        (self.available() >= 8).then(|| self.get_i64().unwrap())
    }

    /// `TryGetString`: checks the length, then decodes (invalid UTF-8 still throws in the game,
    /// reported here as `Err`).
    pub fn try_get_string(&mut self) -> Result<Option<String>, Malformed> {
        match self.peek_u16() {
            // The game checks `AvailableBytes >= len + 1` (len already counts one extra byte).
            Some(len) if self.available() > len as usize => self.get_string().map(Some),
            _ => Ok(None),
        }
    }

    pub fn try_get_bytes_with_length(&mut self) -> Option<Vec<u8>> {
        match self.peek_u16() {
            Some(len) if self.available() >= 2 + len as usize => self.get_bytes_with_length().ok(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_and_arrays_round_trip() {
        let mut w = DataWriter::new();
        w.put_string("")
            .put_string("abc")
            .put_bytes_with_length(&[1, 2])
            .put_bool(true)
            .put_i64(-5);
        assert_eq!(&w.as_bytes()[..7], &[0, 0, 4, 0, b'a', b'b', b'c']);
        let mut r = DataReader::new(w.as_bytes());
        assert_eq!(r.try_get_string(), Ok(Some(String::new())));
        assert_eq!(r.try_get_string(), Ok(Some("abc".into())));
        assert_eq!(r.try_get_bytes_with_length(), Some(vec![1, 2]));
        assert_eq!(r.try_get_bool(), Some(true));
        assert_eq!(r.try_get_i64(), Some(-5));
        assert_eq!(r.available(), 0);
    }

    #[test]
    fn try_get_does_not_consume_on_short_data() {
        let mut r = DataReader::new(&[5, 0, b'a']);
        assert_eq!(r.try_get_string(), Ok(None));
        assert_eq!(r.position(), 0);
        assert_eq!(r.try_get_bytes_with_length(), None);
        assert_eq!(r.try_get_i32(), None);
    }

    #[test]
    fn invalid_utf8_is_an_error_like_the_games_throwing_decoder() {
        let mut r = DataReader::new(&[3, 0, 0xFF, 0xFE]);
        assert_eq!(r.try_get_string(), Err(Malformed));
    }
}
