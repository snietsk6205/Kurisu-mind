//! Meaning as numbers. A small static embedding table (potion-base-8M, int8) is
//! compiled into the binary, so association works offline and needs no second server.

use std::collections::HashMap;
use std::sync::OnceLock;

static TABLE: &[u8] = include_bytes!("../assets/potion-8m-int8.bin");

pub struct Embedder {
    vocab: HashMap<&'static [u8], u32>,
    scales: &'static [u8],
    rows: &'static [u8],
    dim: usize,
}

pub fn embedder() -> &'static Embedder {
    static E: OnceLock<Embedder> = OnceLock::new();
    E.get_or_init(Embedder::load)
}

/// Shorthand for the shared embedder.
pub fn embed(text: &str) -> Vec<f32> {
    embedder().embed(text)
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    // Vectors are stored normalised.
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub fn to_blob(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub fn from_blob(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

impl Embedder {
    fn load() -> Self {
        assert_eq!(&TABLE[..4], b"PTN1", "embedding table is corrupt");
        let word = |at: usize| u32::from_le_bytes(TABLE[at..at + 4].try_into().unwrap()) as usize;
        let (n, dim) = (word(4), word(8));
        let mut at = 12;
        let mut vocab = HashMap::with_capacity(n);
        for id in 0..n {
            let len = TABLE[at] as usize;
            vocab.insert(&TABLE[at + 1..at + 1 + len], id as u32);
            at += 1 + len;
        }
        let (scales, rows) = TABLE[at..].split_at(n * 4);
        assert_eq!(rows.len(), n * dim, "embedding table is truncated");
        Self { vocab, scales, rows, dim }
    }

    /// WordPiece over lower-cased words, the scheme the table was trained with.
    fn tokens(&self, text: &str) -> Vec<u32> {
        let lower = text.to_lowercase();
        let mut out = Vec::new();
        for word in words(&lower) {
            let start = out.len();
            let mut from = 0;
            while from < word.len() {
                let mut to = word.len();
                let hit = loop {
                    if to <= from {
                        break None;
                    }
                    if word.is_char_boundary(to) {
                        let id = if from == 0 {
                            self.vocab.get(&word.as_bytes()[..to])
                        } else {
                            self.vocab.get(format!("##{}", &word[from..to]).as_bytes())
                        };
                        if let Some(id) = id {
                            break Some((*id, to));
                        }
                    }
                    to -= 1;
                };
                match hit {
                    Some((id, end)) => {
                        out.push(id);
                        from = end;
                    }
                    None => {
                        out.truncate(start);
                        break;
                    }
                }
            }
        }
        out
    }

    pub fn embed(&self, text: &str) -> Vec<f32> {
        let mut v = vec![0f32; self.dim];
        for id in self.tokens(text) {
            let id = id as usize;
            let scale = f32::from_le_bytes(self.scales[id * 4..id * 4 + 4].try_into().unwrap());
            for (x, q) in v.iter_mut().zip(&self.rows[id * self.dim..(id + 1) * self.dim]) {
                *x += (*q as i8) as f32 * scale;
            }
        }
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 0.0 {
            v.iter_mut().for_each(|x| *x /= norm);
        }
        v
    }
}

/// Split into runs of word characters and single punctuation marks.
fn words(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        if c.is_alphanumeric() {
            start.get_or_insert(i);
        } else {
            if let Some(s) = start.take() {
                out.push(&text[s..i]);
            }
            if !c.is_whitespace() {
                out.push(&text[i..i + c.len_utf8()]);
            }
        }
    }
    if let Some(s) = start {
        out.push(&text[s..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn related_ideas_sit_closer_than_unrelated_ones() {
        let q = embed("What's my pet's name?");
        let cat = cosine(&q, &embed("Sam's cat is called Miso"));
        let car = cosine(&q, &embed("Sam drives an old green Fiat"));
        assert!(cat > car + 0.1, "cat {cat} car {car}");
    }

    #[test]
    fn blob_round_trip_and_odd_input() {
        let v = embed("naïve café 🧠 déjà vu");
        assert_eq!(from_blob(&to_blob(&v)), v);
        assert!(embed("").iter().all(|x| *x == 0.0));
    }
}
