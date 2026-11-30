//! Minimal bencode (BEP3) for DHT KRPC messages and torrent metadata. Input is hostile:
//! depth and size are bounded, and every error is a value, never a panic.
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Bytes(Vec<u8>),
    List(Vec<Value>),
    Dict(BTreeMap<Vec<u8>, Value>),
}

impl Value {
    pub fn get(&self, k: &str) -> Option<&Value> {
        match self {
            Value::Dict(d) => d.get(k.as_bytes()),
            _ => None,
        }
    }
    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Bytes(b) => Some(b),
            _ => None,
        }
    }
    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }
    pub fn str(s: &str) -> Value {
        Value::Bytes(s.as_bytes().to_vec())
    }
    pub fn dict(items: &[(&str, Value)]) -> Value {
        Value::Dict(items.iter().map(|(k, v)| (k.as_bytes().to_vec(), v.clone())).collect())
    }
}

pub fn encode(v: &Value) -> Vec<u8> {
    let mut o = vec![];
    enc(v, &mut o);
    o
}

fn enc(v: &Value, o: &mut Vec<u8>) {
    match v {
        Value::Int(i) => o.extend_from_slice(format!("i{i}e").as_bytes()),
        Value::Bytes(b) => {
            o.extend_from_slice(format!("{}:", b.len()).as_bytes());
            o.extend_from_slice(b);
        }
        Value::List(l) => {
            o.push(b'l');
            l.iter().for_each(|x| enc(x, o));
            o.push(b'e');
        }
        Value::Dict(d) => {
            o.push(b'd');
            for (k, x) in d {
                enc(&Value::Bytes(k.clone()), o);
                enc(x, o);
            }
            o.push(b'e');
        }
    }
}

/// Decode exactly one value spanning all of `b`.
pub fn decode(b: &[u8]) -> Result<Value> {
    let (v, n) = dec(b, 0, 0)?;
    ensure!(n == b.len(), "trailing bytes after bencode value");
    Ok(v)
}

fn dec(b: &[u8], i: usize, depth: usize) -> Result<(Value, usize)> {
    ensure!(depth < 64, "bencode nested too deeply");
    match b.get(i) {
        Some(b'i') => {
            let end = i + 1 + b[i + 1..].iter().position(|&c| c == b'e').ok_or_else(|| anyhow::anyhow!("unterminated int"))?;
            let s = std::str::from_utf8(&b[i + 1..end])?;
            ensure!(!s.is_empty() && s != "-0" && !(s.len() > 1 && (s.starts_with('0') || s.starts_with("-0"))), "non-canonical int");
            Ok((Value::Int(s.parse()?), end + 1))
        }
        Some(b'l') => {
            let (mut v, mut j) = (vec![], i + 1);
            while b.get(j) != Some(&b'e') {
                ensure!(j < b.len(), "unterminated list");
                let (x, n) = dec(b, j, depth + 1)?;
                v.push(x);
                j = n;
            }
            Ok((Value::List(v), j + 1))
        }
        Some(b'd') => {
            let (mut d, mut j) = (BTreeMap::new(), i + 1);
            while b.get(j) != Some(&b'e') {
                ensure!(j < b.len(), "unterminated dict");
                let (k, n) = dec(b, j, depth + 1)?;
                let Value::Bytes(k) = k else { bail!("dict key is not a string") };
                let (x, n) = dec(b, n, depth + 1)?;
                d.insert(k, x);
                j = n;
            }
            Ok((Value::Dict(d), j + 1))
        }
        Some(c) if c.is_ascii_digit() => {
            let colon = i + b[i..].iter().take(12).position(|&c| c == b':').ok_or_else(|| anyhow::anyhow!("bad string length"))?;
            let len: usize = std::str::from_utf8(&b[i..colon])?.parse()?;
            let start = colon + 1;
            ensure!(len <= b.len().saturating_sub(start), "string runs past the end");
            Ok((Value::Bytes(b[start..start + len].to_vec()), start + len))
        }
        _ => bail!("not bencode"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let v = Value::dict(&[("a", Value::Int(-3)), ("b", Value::List(vec![Value::str("xy"), Value::Int(0)]))]);
        let e = encode(&v);
        assert_eq!(e, b"d1:ai-3e1:bl2:xyi0eee");
        assert_eq!(decode(&e).unwrap(), v);
        for bad in [&b"i01e"[..], b"i-0e", b"5:ab", b"l", b"d1:ae", b"di1ei2ee", b"x", b"i1eX"] {
            assert!(decode(bad).is_err(), "{:?}", String::from_utf8_lossy(bad));
        }
    }
}
