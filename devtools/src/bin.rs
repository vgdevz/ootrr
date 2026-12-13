use ootrr_core::error::{Error, Res};

fn cut() -> Error {
    Error::Format("collision: read past the end")
}

pub fn slice(b: &[u8], o: usize, n: usize) -> Res<&[u8]> {
    b.get(o..o.checked_add(n).ok_or_else(cut)?).ok_or_else(cut)
}

fn arr<const N: usize>(b: &[u8], o: usize) -> Res<[u8; N]> {
    slice(b, o, N)?.try_into().map_err(|_| cut())
}

pub fn u16_at(b: &[u8], o: usize) -> Res<u16> {
    Ok(u16::from_le_bytes(arr(b, o)?))
}

pub fn u32_at(b: &[u8], o: usize) -> Res<u32> {
    Ok(u32::from_le_bytes(arr(b, o)?))
}

pub fn i32_at(b: &[u8], o: usize) -> Res<i32> {
    Ok(i32::from_le_bytes(arr(b, o)?))
}

pub fn i64_at(b: &[u8], o: usize) -> Res<i64> {
    Ok(i64::from_le_bytes(arr(b, o)?))
}

pub fn f32_at(b: &[u8], o: usize) -> Res<f32> {
    Ok(f32::from_le_bytes(arr(b, o)?))
}

pub fn be32_at(b: &[u8], o: usize) -> Res<u32> {
    Ok(u32::from_be_bytes(arr(b, o)?))
}

pub fn floats<const N: usize>(b: &[u8], o: usize) -> Res<[f64; N]> {
    let mut out: [f64; N] = [0.0; N];
    for (i, v) in out.iter_mut().enumerate() {
        *v = f32_at(b, o + 4 * i)? as f64;
    }
    Ok(out)
}

pub fn rel32(b: &[u8], o: usize) -> Res<(usize, usize)> {
    let at: i64 = o as i64 + i32_at(b, o)? as i64;
    let n: i32 = i32_at(b, o + 4)?;
    Ok((usize::try_from(at).map_err(|_| cut())?, usize::try_from(n).map_err(|_| cut())?))
}

pub fn rel64(b: &[u8], o: usize) -> Res<(usize, usize)> {
    let at: i64 = (o as i64).checked_add(i64_at(b, o)?).ok_or_else(cut)?;
    let n: i32 = i32_at(b, o + 8)?;
    Ok((usize::try_from(at).map_err(|_| cut())?, usize::try_from(n).map_err(|_| cut())?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_little_endian_and_never_past_the_end() {
        let b: [u8; 8] = [1, 0, 0, 0, 0, 0, 128, 63];
        assert_eq!(u32_at(&b, 0).unwrap(), 1);
        assert_eq!(be32_at(&b, 0).unwrap(), 0x0100_0000);
        assert_eq!(f32_at(&b, 4).unwrap(), 1.0);
        assert!(u32_at(&b, 5).is_err());
        assert!(u32_at(&b, usize::MAX).is_err());
        assert!(i64_at(&b, 1).is_err());
    }

    #[test]
    fn offsets_are_from_where_they_stand() {
        let mut b: Vec<u8> = vec![0; 16];
        b[4..8].copy_from_slice(&8i32.to_le_bytes());
        b[8..12].copy_from_slice(&3i32.to_le_bytes());
        assert_eq!(rel32(&b, 4).unwrap(), (12, 3));
        b[4..8].copy_from_slice(&(-9i32).to_le_bytes());
        assert!(rel32(&b, 4).is_err());
    }
}
