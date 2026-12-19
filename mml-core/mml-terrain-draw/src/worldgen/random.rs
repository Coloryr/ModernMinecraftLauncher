//! 原版 Minecraft 随机数生成器与位置哈希
//!
//! 照搬客户端 jar 中 `RandomSupport`、`Xoroshiro128PlusPlus`、
//! `XoroshiroRandomSource`、`LegacyRandomSource` 与 `Mth.getSeed`。

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};

static SEED_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 生成每次调用都不同的 64 位随机世界种子
pub fn random_world_seed() -> i64 {
    let mut hasher = RandomState::new().build_hasher();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = SEED_COUNTER.fetch_add(1, Ordering::Relaxed);
    hasher.write_u64(nanos);
    hasher.write_u64(seq);
    mix_stafford13(hasher.finish() ^ seq.wrapping_mul(0x9e37_79b9_7f4a_7c15)) as i64
}

/// 随机世界坐标分量的半径，单位方块；留出切片宽度后仍在原版世界边界内
const RANDOM_WORLD_COORD_RADIUS: u32 = 29_000_000;

/// 在 ±29,000,000 方块内随机取一个世界坐标分量
pub fn random_world_coord() -> i32 {
    let span = u64::from(RANDOM_WORLD_COORD_RADIUS) * 2 + 1;
    ((random_world_seed() as u64) % span) as i32 - RANDOM_WORLD_COORD_RADIUS as i32
}

/// Stafford13 混淆函数，把 64 位种子均匀散列
pub fn mix_stafford13(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// 将 64 位世界种子扩展为未混合的 128 位种子
pub fn upgrade_seed_to_128bit_unmixed(seed: i64) -> (u64, u64) {
    let lo = (seed as u64) ^ 0x6a09_e667_f3bc_c909;
    let hi = lo.wrapping_add(0x9e37_79b9_7f4a_7c15);
    (lo, hi)
}

/// 将 64 位世界种子扩展并混合为 128 位种子
pub fn upgrade_seed_to_128bit(seed: i64) -> (u64, u64) {
    let (lo, hi) = upgrade_seed_to_128bit_unmixed(seed);
    (mix_stafford13(lo), mix_stafford13(hi))
}

/// 对字符串做 MD5 摘要并取大端序高/低 64 位，对应 `RandomSupport.seedFromHashOf`
pub fn seed_from_hash_of(name: &str) -> (u64, u64) {
    let digest = Md5::digest(name.as_bytes());
    let lo = u64::from_be_bytes(digest[0..8].try_into().unwrap());
    let hi = u64::from_be_bytes(digest[8..16].try_into().unwrap());
    (lo, hi)
}

/// 原版 `Mth.getSeed(x, y, z)` 位置种子哈希
pub fn mth_get_seed(x: i32, y: i32, z: i32) -> i64 {
    let i = (x as i64)
        .wrapping_mul(3_129_871)
        ^ (z as i64).wrapping_mul(116_129_781)
        ^ (y as i64);
    let i = i
        .wrapping_mul(i)
        .wrapping_mul(42_317_861)
        .wrapping_add(i.wrapping_mul(11));
    i >> 16
}

/// 将字符串或数字种子解析为原版 64 位世界种子，空串或解析失败按 Java String.hashCode 计算
pub fn parse_world_seed(raw: &str) -> i64 {
    let trimmed = raw.trim();
    if let Ok(num) = trimmed.parse::<i64>() {
        return num;
    }
    let mut h: i32 = 0;
    for unit in trimmed.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(unit as i32);
    }
    h as i64
}

/// 原版 `XoroshiroRandomSource`
#[derive(Debug, Clone)]
pub struct XoroshiroRandomSource {
    /// 低 64 位状态
    lo: u64,
    /// 高 64 位状态
    hi: u64,
}

impl XoroshiroRandomSource {
    /// 由 64 位整数种子创建，内部先升级并混淆为 128 位状态
    pub fn new(seed: i64) -> Self {
        let (lo, hi) = upgrade_seed_to_128bit(seed);
        Self::from_seed(lo, hi)
    }

    /// 直接由 128 位种子创建，全零时回退黄金/白银比例常量
    pub fn from_seed(lo: u64, hi: u64) -> Self {
        if (lo | hi) == 0 {
            Self {
                lo: 0x9e37_79b9_7f4a_7c15,
                hi: 0x6a09_e667_f3bc_c909,
            }
        } else {
            Self { lo, hi }
        }
    }

    /// 生成下一个 64 位无符号/有符号随机整数（Xoroshiro128++）
    #[inline]
    pub fn next_long(&mut self) -> u64 {
        let l = self.lo;
        let m = self.hi;
        let n = l.wrapping_add(m).rotate_left(17).wrapping_add(l);
        let m = m ^ l;
        self.lo = l.rotate_left(49) ^ m ^ (m << 21);
        self.hi = m.rotate_left(28);
        n
    }

    /// 取高 `bits` 位
    #[inline]
    fn next_bits(&mut self, bits: u32) -> u64 {
        self.next_long() >> (64 - bits)
    }

    /// 返回 `[0, 2^32)` 随机有符号 32 位整数
    #[inline]
    pub fn next_int(&mut self) -> i32 {
        self.next_long() as i32
    }

    /// 返回 `[0, bound)` 均匀分布整数，使用无偏 Lemire 拒绝采样
    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        assert!(bound > 0, "bound 必须大于 0");
        let b = bound as u64;
        let mut r = (self.next_int() as u32) as u64;
        let mut prod = r * b;
        let mut low = prod & 0xffff_ffff;
        if low < b {
            let threshold = ((!bound + 1) as u32 % bound as u32) as u64;
            while low < threshold {
                r = (self.next_int() as u32) as u64;
                prod = r * b;
                low = prod & 0xffff_ffff;
            }
        }
        (prod >> 32) as i32
    }

    /// 返回 `[0.0, 1.0)` 单精度浮点数
    #[inline]
    pub fn next_float(&mut self) -> f32 {
        self.next_bits(24) as f32 * 5.960_464_5e-8
    }

    /// 返回 `[0.0, 1.0)` 双精度浮点数
    #[inline]
    pub fn next_double(&mut self) -> f64 {
        self.next_bits(53) as f64 * 1.110_223_024_625_156_5e-16
    }

    /// 跳过 `count` 次 `next_long`
    #[inline]
    pub fn consume_count(&mut self, count: usize) {
        for _ in 0..count {
            let _ = self.next_long();
        }
    }

    /// 派生位置随机工厂
    pub fn fork_positional(&mut self) -> XoroshiroPositionalRandomFactory {
        let lo = self.next_long();
        let hi = self.next_long();
        XoroshiroPositionalRandomFactory {
            seed_lo: lo,
            seed_hi: hi,
        }
    }
}

/// 原版 `XoroshiroPositionalRandomFactory`
#[derive(Debug, Clone, Copy)]
pub struct XoroshiroPositionalRandomFactory {
    /// 工厂低 64 位种子
    pub seed_lo: u64,
    /// 工厂高 64 位种子
    pub seed_hi: u64,
}

impl XoroshiroPositionalRandomFactory {
    /// 按三维整数方块坐标派生独立随机源
    #[inline]
    pub fn at(&self, x: i32, y: i32, z: i32) -> XoroshiroRandomSource {
        let pos_seed = mth_get_seed(x, y, z) as u64;
        XoroshiroRandomSource::from_seed(pos_seed ^ self.seed_lo, self.seed_hi)
    }

    /// 按资源名（如 `minecraft:continentalness`、`octave_-9`）MD5 异或派生随机源
    pub fn from_hash_of(&self, name: &str) -> XoroshiroRandomSource {
        let (h_lo, h_hi) = seed_from_hash_of(name);
        XoroshiroRandomSource::from_seed(h_lo ^ self.seed_lo, h_hi ^ self.seed_hi)
    }
}

/// 原版 Java 48 位 LCG 传统随机源，用于部分矿脉/植被区块装饰
#[derive(Debug, Clone)]
pub struct LegacyRandomSource {
    /// 48 位内部状态
    seed: u64,
}

impl LegacyRandomSource {
    const MODULUS_MASK: u64 = (1u64 << 48) - 1;
    const MULTIPLIER: u64 = 0x5deece66d;
    const INCREMENT: u64 = 11;

    /// 创建并按 Java `Random` 规则混淆初始种子
    pub fn new(seed: i64) -> Self {
        Self {
            seed: ((seed as u64) ^ Self::MULTIPLIER) & Self::MODULUS_MASK,
        }
    }

    /// 取指定比特数
    #[inline]
    pub fn next_bits(&mut self, bits: u32) -> i32 {
        self.seed = (self
            .seed
            .wrapping_mul(Self::MULTIPLIER)
            .wrapping_add(Self::INCREMENT))
            & Self::MODULUS_MASK;
        (self.seed >> (48 - bits)) as i32
    }

    /// 返回 `[0, bound)` 整数
    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        assert!(bound > 0);
        if (bound & -bound) == bound {
            return (((bound as i64) * (self.next_bits(31) as i64)) >> 31) as i32;
        }
        loop {
            let bits = self.next_bits(31);
            let val = bits % bound;
            if bits - val + (bound - 1) >= 0 {
                return val;
            }
        }
    }

    /// 返回 `[0.0, 1.0)` 双精度浮点数
    #[inline]
    pub fn next_double(&mut self) -> f64 {
        let hi = (self.next_bits(26) as i64) << 27;
        let lo = self.next_bits(27) as i64;
        (hi + lo) as f64 / ((1u64 << 53) as f64)
    }

    /// 跳过 `count` 次随机步进
    pub fn consume_count(&mut self, count: usize) {
        for _ in 0..count {
            let _ = self.next_bits(32);
        }
    }

    /// 原版 `setDecorationSeed(worldSeed, blockX, blockZ)`
    pub fn set_decoration_seed(world_seed: i64, block_x: i32, block_z: i32) -> Self {
        let mut rng = Self::new(world_seed);
        let a = rng.next_long() | 1;
        let b = rng.next_long() | 1;
        let seed = ((block_x as i64).wrapping_mul(a).wrapping_add((block_z as i64).wrapping_mul(b)))
            ^ world_seed;
        Self::new(seed)
    }

    /// 取 64 位长整数
    pub fn next_long(&mut self) -> i64 {
        let hi = (self.next_bits(32) as i64) << 32;
        let lo = self.next_bits(32) as i64;
        hi.wrapping_add(lo)
    }
}
