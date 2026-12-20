use crate::Result;
use std::collections::BTreeSet;

const N: usize = 624;

const M: usize = 397;

pub(super) struct PythonRandom {
    mt: [u32; N],
    index: usize,
}

impl PythonRandom {
    pub(super) fn new(seed: u64) -> Self {
        let mut r = Self {
            mt: [0; N],
            index: N,
        };
        r.mt[0] = 19650218;
        for i in 1..N {
            r.mt[i] = 1812433253u32
                .wrapping_mul(r.mt[i - 1] ^ (r.mt[i - 1] >> 30))
                .wrapping_add(i as u32);
        }
        let words = [seed as u32, (seed >> 32) as u32];
        let len = if words[1] == 0 { 1 } else { 2 };
        let (mut i, mut j) = (1, 0);
        for _ in 0..N.max(len) {
            r.mt[i] = (r.mt[i] ^ (r.mt[i - 1] ^ (r.mt[i - 1] >> 30)).wrapping_mul(1664525))
                .wrapping_add(words[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                r.mt[0] = r.mt[N - 1];
                i = 1;
            }
            if j >= len {
                j = 0;
            }
        }
        for _ in 0..N - 1 {
            r.mt[i] = (r.mt[i] ^ (r.mt[i - 1] ^ (r.mt[i - 1] >> 30)).wrapping_mul(1566083941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                r.mt[0] = r.mt[N - 1];
                i = 1;
            }
        }
        r.mt[0] = 0x80000000;
        r
    }
    fn next(&mut self) -> u32 {
        if self.index >= N {
            for i in 0..N {
                let y = (self.mt[i] & 0x80000000) | (self.mt[(i + 1) % N] & 0x7fffffff);
                self.mt[i] =
                    self.mt[(i + M) % N] ^ (y >> 1) ^ if y & 1 != 0 { 0x9908b0df } else { 0 };
            }
            self.index = 0;
        }
        let mut y = self.mt[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c5680;
        y ^= (y << 15) & 0xefc60000;
        y ^ (y >> 18)
    }
    fn bits(&mut self, k: u32) -> u64 {
        if k <= 32 {
            (self.next() >> (32 - k)) as u64
        } else {
            let low = self.next() as u64;
            let high = (self.next() >> (64 - k)) as u64;
            low | (high << 32)
        }
    }
    fn below(&mut self, n: u64) -> u64 {
        let k = 64 - n.leading_zeros();
        loop {
            let v = self.bits(k);
            if v < n {
                return v;
            }
        }
    }
    pub(super) fn randint(&mut self, p: (u64, u64)) -> u64 {
        p.0 + self.below(p.1 - p.0 + 1)
    }
    pub(super) fn choice<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.below(values.len() as u64) as usize]
    }
    pub(super) fn sample<T: Copy>(&mut self, values: &[T], k: usize) -> Result<Vec<T>> {
        if k > values.len() {
            return Err("サンプルの件数が候補数を超えています".into());
        }
        let n = values.len();
        let mut set_size = 21;
        if k > 5 {
            let mut pow = 1;
            while pow < k * 3 {
                pow *= 4;
            }
            set_size += pow;
        }
        let mut out = Vec::with_capacity(k);
        if n <= set_size {
            let mut pool = values.to_vec();
            for i in 0..k {
                let j = self.below((n - i) as u64) as usize;
                out.push(pool[j]);
                pool[j] = pool[n - i - 1];
            }
        } else {
            let mut selected = BTreeSet::new();
            for _ in 0..k {
                let mut j = self.below(n as u64) as usize;
                while !selected.insert(j) {
                    j = self.below(n as u64) as usize;
                }
                out.push(values[j]);
            }
        }
        Ok(out)
    }
}
