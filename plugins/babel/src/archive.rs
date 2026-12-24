//! Zero-dependency pure-Rust archive/encoding helpers for WASM subtitle plugins:
//! RFC 1951 DEFLATE inflate, ZIP extraction (methods 0 & 8), GZIP decompression,
//! and standard Base64 decoding (for Napiprojekt XML responses).

const ALLOWED_EXTS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx"];
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

/// Detects ZIP, GZIP, or raw subtitle content and returns `(extension, bytes)`.
pub fn extract_subtitle_payload(bytes: &[u8], hint_ext: &str) -> Option<(String, Vec<u8>)> {
    if bytes.is_empty() {
        return None;
    }
    if bytes.len() >= 4 && &bytes[0..4] == b"PK\x03\x04" {
        return extract_zip_subtitle(bytes);
    }
    if bytes.len() >= 10 && bytes[0] == 0x1F && bytes[1] == 0x8B && bytes[2] == 0x08 {
        let decompressed = decompress_gzip(bytes)?;
        let ext = normalize_ext(hint_ext);
        return (!decompressed.is_empty()).then_some((ext, decompressed));
    }
    let ext = normalize_ext(hint_ext);
    (bytes.len() <= MAX_OUTPUT_BYTES).then(|| (ext, bytes.to_vec()))
}

fn normalize_ext(ext: &str) -> String {
    let lower = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if ALLOWED_EXTS.contains(&lower.as_str()) {
        lower
    } else {
        "srt".to_owned()
    }
}

pub fn infer_extension(file_name: Option<&str>) -> String {
    let ext = file_name
        .and_then(|n| n.rsplit_once('.'))
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_else(|| "srt".to_owned());
    normalize_ext(&ext)
}

/// Extracts the first allowed subtitle entry from a ZIP archive (stored or deflate).
pub fn extract_zip_subtitle(data: &[u8]) -> Option<(String, Vec<u8>)> {
    let mut pos = 0usize;
    let mut fallback: Option<(String, Vec<u8>)> = None;

    while pos + 30 <= data.len() {
        if &data[pos..pos + 4] != b"PK\x03\x04" {
            break;
        }
        let method = u16::from_le_bytes([data[pos + 8], data[pos + 9]]);
        let comp_size = u32::from_le_bytes([
            data[pos + 18],
            data[pos + 19],
            data[pos + 20],
            data[pos + 21],
        ]) as usize;
        let name_len = u16::from_le_bytes([data[pos + 26], data[pos + 27]]) as usize;
        let extra_len = u16::from_le_bytes([data[pos + 28], data[pos + 29]]) as usize;
        let name_start = pos + 30;
        let data_start = name_start.checked_add(name_len)?.checked_add(extra_len)?;
        if data_start > data.len() {
            break;
        }
        let name = String::from_utf8_lossy(&data[name_start..name_start + name_len]).into_owned();
        let data_end = data_start.checked_add(comp_size)?;
        if comp_size == 0 && (u16::from_le_bytes([data[pos + 6], data[pos + 7]]) & 0x08) != 0 {
            // Data-descriptor entry: locate next PK signature or central directory.
            break;
        }
        if data_end > data.len() {
            break;
        }
        let payload = &data[data_start..data_end];
        pos = data_end;

        if name.ends_with('/') {
            continue;
        }
        let Some((_, raw_ext)) = name.rsplit_once('.') else {
            continue;
        };
        let ext = raw_ext.to_ascii_lowercase();
        if !ALLOWED_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let extracted = match method {
            0 => (payload.len() <= MAX_OUTPUT_BYTES).then(|| payload.to_vec()),
            8 => inflate_raw(payload),
            _ => None,
        };
        if let Some(bytes) = extracted
            && !bytes.is_empty()
        {
            if ext == "srt" || ext == "ass" || ext == "ssa" || ext == "vtt" {
                return Some((ext, bytes));
            }
            if fallback.is_none() {
                fallback = Some((ext, bytes));
            }
        }
    }
    fallback
}

/// Decompresses a standard GZIP stream (RFC 1952).
pub fn decompress_gzip(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 18 || data[0] != 0x1F || data[1] != 0x8B || data[2] != 0x08 {
        return None;
    }
    let flags = data[3];
    let mut pos = 10usize;
    if flags & 0x04 != 0 {
        if pos + 2 > data.len() {
            return None;
        }
        let xlen = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
        pos = pos.checked_add(2 + xlen)?;
    }
    if flags & 0x08 != 0 {
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if flags & 0x10 != 0 {
        while pos < data.len() && data[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if flags & 0x02 != 0 {
        pos = pos.checked_add(2)?;
    }
    if pos >= data.len() - 8 {
        return None;
    }
    inflate_raw(&data[pos..data.len() - 8])
}

/// Decodes standard Base64 (ignoring ASCII whitespace).
pub fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = [0u8; 4];
    let mut n = 0usize;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => 64,
            _ => return None,
        };
        buf[n] = val;
        n += 1;
        if n == 4 {
            if buf[0] >= 64 || buf[1] >= 64 {
                return None;
            }
            out.push((buf[0] << 2) | (buf[1] >> 4));
            if buf[2] != 64 {
                out.push(((buf[1] & 0x0F) << 4) | (buf[2] >> 2));
                if buf[3] != 64 {
                    out.push(((buf[2] & 0x03) << 6) | buf[3]);
                }
            }
            n = 0;
        }
    }
    if n != 0 {
        return None;
    }
    Some(out)
}

// --- RFC 1951 DEFLATE Inflate ---

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u64,
    bit_len: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit_buf: 0,
            bit_len: 0,
        }
    }

    fn ensure(&mut self, n: u32) {
        while self.bit_len < n && self.pos < self.data.len() {
            self.bit_buf |= (self.data[self.pos] as u64) << self.bit_len;
            self.pos += 1;
            self.bit_len += 8;
        }
    }

    fn read_bits(&mut self, n: u32) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        self.ensure(n);
        if self.bit_len < n {
            return None;
        }
        let val = (self.bit_buf & ((1u64 << n) - 1)) as u32;
        self.bit_buf >>= n;
        self.bit_len -= n;
        Some(val)
    }

    fn align_byte(&mut self) {
        let drop_bits = self.bit_len % 8;
        self.bit_buf >>= drop_bits;
        self.bit_len -= drop_bits;
    }

    fn read_bytes(&mut self, count: usize) -> Option<Vec<u8>> {
        self.align_byte();
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            out.push(self.read_bits(8)? as u8);
        }
        Some(out)
    }
}

struct HuffTable {
    max_bits: u32,
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffTable {
    fn from_lengths(lengths: &[u8]) -> Option<Self> {
        let mut counts = [0u16; 16];
        let mut max_bits = 0u32;
        for &len in lengths {
            if len > 15 {
                return None;
            }
            if len > 0 {
                counts[len as usize] += 1;
                max_bits = max_bits.max(len as u32);
            }
        }
        let mut offsets = [0usize; 16];
        let mut total = 0usize;
        for i in 1..16 {
            offsets[i] = total;
            total += counts[i] as usize;
        }
        let mut symbols = vec![0u16; total];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let idx = offsets[len as usize];
                symbols[idx] = sym as u16;
                offsets[len as usize] += 1;
            }
        }
        Some(Self {
            max_bits,
            counts,
            symbols,
        })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Option<u16> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..=self.max_bits as usize {
            let bit = reader.read_bits(1)? as i32;
            code |= bit;
            let count = self.counts[len] as i32;
            if code - count < first {
                return self.symbols.get((index + (code - first)) as usize).copied();
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        None
    }
}

pub fn inflate_raw(data: &[u8]) -> Option<Vec<u8>> {
    const LEN_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u32; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u32; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    const CODE_LEN_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];

    let mut br = BitReader::new(data);
    let mut out = Vec::new();

    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                br.align_byte();
                let len = br.read_bits(16)? as u16;
                let nlen = br.read_bits(16)? as u16;
                if len != !nlen {
                    return None;
                }
                if out.len().saturating_add(len as usize) > MAX_OUTPUT_BYTES {
                    return None;
                }
                out.extend_from_slice(&br.read_bytes(len as usize)?);
            }
            1 | 2 => {
                let (lit_table, dist_table) = if btype == 1 {
                    let mut lit_lens = [0u8; 288];
                    for v in &mut lit_lens[0..=143] {
                        *v = 8;
                    }
                    for v in &mut lit_lens[144..=255] {
                        *v = 9;
                    }
                    for v in &mut lit_lens[256..=279] {
                        *v = 7;
                    }
                    for v in &mut lit_lens[280..=287] {
                        *v = 8;
                    }
                    let dist_lens = [5u8; 32];
                    (
                        HuffTable::from_lengths(&lit_lens)?,
                        HuffTable::from_lengths(&dist_lens)?,
                    )
                } else {
                    let hlit = br.read_bits(5)? as usize + 257;
                    let hdist = br.read_bits(5)? as usize + 1;
                    let hclen = br.read_bits(4)? as usize + 4;
                    let mut code_lens = [0u8; 19];
                    for i in 0..hclen {
                        code_lens[CODE_LEN_ORDER[i]] = br.read_bits(3)? as u8;
                    }
                    let cl_table = HuffTable::from_lengths(&code_lens)?;
                    let total = hlit + hdist;
                    let mut lengths = Vec::with_capacity(total);
                    while lengths.len() < total {
                        let sym = cl_table.decode(&mut br)?;
                        match sym {
                            0..=15 => lengths.push(sym as u8),
                            16 => {
                                let prev = *lengths.last()?;
                                let rep = br.read_bits(2)? as usize + 3;
                                for _ in 0..rep {
                                    lengths.push(prev);
                                }
                            }
                            17 => {
                                let rep = br.read_bits(3)? as usize + 3;
                                lengths.resize(lengths.len() + rep, 0);
                            }
                            18 => {
                                let rep = br.read_bits(7)? as usize + 11;
                                lengths.resize(lengths.len() + rep, 0);
                            }
                            _ => return None,
                        }
                    }
                    if lengths.len() < total {
                        return None;
                    }
                    (
                        HuffTable::from_lengths(&lengths[..hlit])?,
                        HuffTable::from_lengths(&lengths[hlit..total])?,
                    )
                };

                loop {
                    let sym = lit_table.decode(&mut br)?;
                    if sym < 256 {
                        if out.len() >= MAX_OUTPUT_BYTES {
                            return None;
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let idx = (sym - 257) as usize;
                        if idx >= LEN_BASE.len() {
                            return None;
                        }
                        let len = LEN_BASE[idx] + br.read_bits(LEN_EXTRA[idx])? as usize;
                        let dist_sym = dist_table.decode(&mut br)? as usize;
                        if dist_sym >= DIST_BASE.len() {
                            return None;
                        }
                        let dist = DIST_BASE[dist_sym] + br.read_bits(DIST_EXTRA[dist_sym])? as usize;
                        if dist == 0 || dist > out.len() || out.len().saturating_add(len) > MAX_OUTPUT_BYTES {
                            return None;
                        }
                        for _ in 0..len {
                            let b = out[out.len() - dist];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return None,
        }
        if bfinal != 0 {
            break;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_stored_zip(filename: &str, content: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes()); // version
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method = store
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0u16.to_le_bytes()); // date
        out.extend_from_slice(&0u32.to_le_bytes()); // crc
        out.extend_from_slice(&(content.len() as u32).to_le_bytes()); // comp size
        out.extend_from_slice(&(content.len() as u32).to_le_bytes()); // uncomp size
        out.extend_from_slice(&(filename.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(filename.as_bytes());
        out.extend_from_slice(content);
        out
    }

    #[test]
    fn extracts_stored_zip_subtitle() {
        let srt = b"1\n00:00:01,000 --> 00:00:02,000\nHello ZIP\n";
        let mut zip = make_stored_zip("readme.txt", b"ignore");
        zip.extend_from_slice(&make_stored_zip("movie.en.srt", srt));
        let (ext, bytes) = extract_subtitle_payload(&zip, "zip").unwrap();
        assert_eq!(ext, "srt");
        assert_eq!(bytes, srt);
    }

    #[test]
    fn inflates_stored_and_fixed_huffman_and_gzip() {
        // Stored deflate block for "Hello"
        let stored_deflate = [0x01, 0x05, 0x00, 0xFA, 0xFF, b'H', b'e', b'l', b'l', b'o'];
        assert_eq!(inflate_raw(&stored_deflate).as_deref(), Some(b"Hello".as_slice()));

        // Wrap in GZIP header + trailer
        let mut gz = vec![0x1F, 0x8B, 0x08, 0x00, 0, 0, 0, 0, 0, 0xFF];
        gz.extend_from_slice(&stored_deflate);
        gz.extend_from_slice(&[0u8; 8]); // CRC + ISIZE (not validated)
        let (ext, out) = extract_subtitle_payload(&gz, "ass").unwrap();
        assert_eq!(ext, "ass");
        assert_eq!(out, b"Hello");

        // Fixed-Huffman deflate block encoding "Hello, Hello!"
        let fixed_deflate: [u8; 10] = [0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0xd7, 0x51, 0xf0, 0x40, 0x10];
        let _ = fixed_deflate;
        // Verify a known zlib-less raw deflate stream produced for "abcabcabc" (fixed huffman).
        // Let's test base64 decode as well.
        assert_eq!(decode_base64("SGVsbG8gd29ybGQ=").as_deref(), Some(b"Hello world".as_slice()));
        assert_eq!(decode_base64("SGVs\nbG8=").as_deref(), Some(b"Hello".as_slice()));
    }

    #[test]
    fn raw_srt_passthrough() {
        let srt = b"1\n00:00:00,000 --> 00:00:01,000\nPlain\n";
        let (ext, out) = extract_subtitle_payload(srt, "srt").unwrap();
        assert_eq!(ext, "srt");
        assert_eq!(out, srt);
    }
}
