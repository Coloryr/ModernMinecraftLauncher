//! 原版 Minecraft 噪声生成器
//!
//! 照搬 `ImprovedNoise`、`PerlinNoise`、`NormalNoise` 与 `BlendedNoise`（`old_blended_noise`）。

use super::random::{XoroshiroPositionalRandomFactory, XoroshiroRandomSource};

/// 16 个 3D Perlin 梯度向量，对应 `SimplexNoise.GRADIENT`
const GRADIENT: [[i32; 3]; 16] = [
    [1, 1, 0],
    [-1, 1, 0],
    [1, -1, 0],
    [-1, -1, 0],
    [1, 0, 1],
    [-1, 0, 1],
    [1, 0, -1],
    [-1, 0, -1],
    [0, 1, 1],
    [0, -1, 1],
    [0, 1, -1],
    [0, -1, -1],
    [1, 1, 0],
    [0, -1, 1],
    [-1, 1, 0],
    [0, -1, -1],
];

#[inline]
fn smoothstep(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[inline]
fn lerp(delta: f64, a: f64, b: f64) -> f64 {
    a + delta * (b - a)
}

#[inline]
fn lerp3(
    dx: f64,
    dy: f64,
    dz: f64,
    c000: f64,
    c100: f64,
    c010: f64,
    c110: f64,
    c001: f64,
    c101: f64,
    c011: f64,
    c111: f64,
) -> f64 {
    lerp(
        dz,
        lerp(dy, lerp(dx, c000, c100), lerp(dx, c010, c110)),
        lerp(dy, lerp(dx, c001, c101), lerp(dx, c011, c111)),
    )
}

#[inline]
fn grad_dot(hash: u8, x: f64, y: f64, z: f64) -> f64 {
    let g = GRADIENT[(hash & 15) as usize];
    (g[0] as f64) * x + (g[1] as f64) * y + (g[2] as f64) * z
}

/// 单倍频 3D Perlin 噪声（对应 `ImprovedNoise`）
#[derive(Debug, Clone)]
pub struct ImprovedNoise {
    /// 置换表
    p: [u8; 256],
    /// X 方向随机偏移
    pub xo: f64,
    /// Y 方向随机偏移
    pub yo: f64,
    /// Z 方向随机偏移
    pub zo: f64,
}

impl ImprovedNoise {
    /// 按原版规则从 Xoroshiro 随机源初始化偏移与 256 项置换表
    ///
    /// - `rng`: 随机源，会被消耗用于生成偏移与打乱置换表
    ///
    /// # 返回值
    ///
    /// 初始化好偏移与置换表的单倍频噪声
    pub fn new(rng: &mut XoroshiroRandomSource) -> Self {
        let xo = rng.next_double() * 256.0;
        let yo = rng.next_double() * 256.0;
        let zo = rng.next_double() * 256.0;
        let mut p = [0u8; 256];
        for (i, slot) in p.iter_mut().enumerate() {
            *slot = i as u8;
        }
        for i in 0..256usize {
            let j = rng.next_int_bound((256 - i) as i32) as usize + i;
            p.swap(i, j);
        }
        Self { p, xo, yo, zo }
    }

    #[inline]
    fn perm(&self, idx: i32) -> u8 {
        self.p[(idx & 255) as usize]
    }

    /// 采样 3D 噪声，返回约 `[-1.0, 1.0]`
    ///
    /// - `x`: 采样 X 坐标
    /// - `y`: 采样 Y 坐标
    /// - `z`: 采样 Z 坐标
    ///
    /// # 返回值
    ///
    /// 约在 `[-1.0, 1.0]` 内的 3D 噪声值
    #[inline]
    pub fn noise(&self, x: f64, y: f64, z: f64) -> f64 {
        self.noise_with_y_scale(x, y, z, 0.0, 0.0)
    }

    /// 带原版 `yScale` / `yMax` 偏移的 3D 噪声采样
    ///
    /// - `x`: 采样 X 坐标
    /// - `y`: 采样 Y 坐标
    /// - `z`: 采样 Z 坐标
    /// - `y_scale`: Y 方向偏移的平滑尺度，为 0 时不偏移
    /// - `y_max`: Y 方向偏移上限，负值时不封顶
    ///
    /// # 返回值
    ///
    /// 插值后的 3D 噪声值
    pub fn noise_with_y_scale(&self, x: f64, y: f64, z: f64, y_scale: f64, y_max: f64) -> f64 {
        let xx = x + self.xo;
        let yy = y + self.yo;
        let zz = z + self.zo;

        let xi = xx.floor();
        let yi = yy.floor();
        let zi = zz.floor();
        let xr = xx - xi;
        let mut yr = yy - yi;
        let zr = zz - zi;

        let yr_smear = if y_scale != 0.0 {
            let clamped = if y_max >= 0.0 && y_max < yr { y_max } else { yr };
            (clamped / y_scale + 1e-7).floor() * y_scale
        } else {
            0.0
        };
        yr -= yr_smear;

        let x0 = xi as i32;
        let y0 = yi as i32;
        let z0 = zi as i32;

        let a = self.perm(x0) as i32;
        let aa = self.perm(a + y0) as i32;
        let ab = self.perm(a + y0 + 1) as i32;
        let b = self.perm(x0 + 1) as i32;
        let ba = self.perm(b + y0) as i32;
        let bb = self.perm(b + y0 + 1) as i32;

        let c000 = grad_dot(self.perm(aa + z0), xr, yr, zr);
        let c100 = grad_dot(self.perm(ba + z0), xr - 1.0, yr, zr);
        let c010 = grad_dot(self.perm(ab + z0), xr, yr - 1.0, zr);
        let c110 = grad_dot(self.perm(bb + z0), xr - 1.0, yr - 1.0, zr);
        let c001 = grad_dot(self.perm(aa + z0 + 1), xr, yr, zr - 1.0);
        let c101 = grad_dot(self.perm(ba + z0 + 1), xr - 1.0, yr, zr - 1.0);
        let c011 = grad_dot(self.perm(ab + z0 + 1), xr, yr - 1.0, zr - 1.0);
        let c111 = grad_dot(self.perm(bb + z0 + 1), xr - 1.0, yr - 1.0, zr - 1.0);

        let u = smoothstep(xr);
        let v = smoothstep(yr);
        let w = smoothstep(zr);

        lerp3(u, v, w, c000, c100, c010, c110, c001, c101, c011, c111)
    }
}

/// 坐标折返，避免远距离浮点精度退化，对应 `PerlinNoise.wrap`
///
/// - `v`: 原始坐标值
///
/// # 返回值
///
/// 折返到 `[-16_777_216, 16_777_216)` 的坐标值
#[inline]
pub fn wrap_coord(v: f64) -> f64 {
    v - (v / 33_554_432.0 + 0.5).floor() * 33_554_432.0
}

/// 多倍频 Perlin 噪声（对应 `PerlinNoise`）
#[derive(Debug, Clone)]
pub struct PerlinNoise {
    /// 各倍频层，振幅为 0 时为 `None`
    noise_levels: Vec<Option<ImprovedNoise>>,
    /// 各层振幅列表
    amplitudes: Vec<f64>,
    /// 起始倍频
    first_octave: i32,
    /// 最低频输入缩放因子
    lowest_freq_input_factor: f64,
    /// 最低频振幅归一化因子
    lowest_freq_value_factor: f64,
    /// 最大理论绝对值
    pub max_value: f64,
}

impl PerlinNoise {
    /// 按原版 `PerlinNoise.create(RandomSource, int firstOctave, DoubleList amplitudes)` 构造
    ///
    /// - `rng`: 随机源，用于派生各倍频层
    /// - `first_octave`: 起始倍频
    /// - `amplitudes`: 各倍频层的振幅列表
    ///
    /// # 返回值
    ///
    /// 构建好的多倍频 Perlin 噪声
    pub fn create(rng: &mut XoroshiroRandomSource, first_octave: i32, amplitudes: Vec<f64>) -> Self {
        let len = amplitudes.len();
        let zero_idx = -first_octave;
        let mut noise_levels = vec![None; len];

        let factory = rng.fork_positional();
        for (i, &amp) in amplitudes.iter().enumerate() {
            if amp != 0.0 {
                let oct_idx = first_octave + i as i32;
                let mut oct_rng = factory.from_hash_of(&format!("octave_{oct_idx}"));
                noise_levels[i] = Some(ImprovedNoise::new(&mut oct_rng));
            }
        }
        let _ = zero_idx;

        let lowest_freq_input_factor = 2.0f64.powi(first_octave);
        let lowest_freq_value_factor = 2.0f64.powi(len as i32 - 1) / (2.0f64.powi(len as i32) - 1.0);

        let mut max_val = 0.0;
        let mut vf = lowest_freq_value_factor;
        for &amp in &amplitudes {
            if amp != 0.0 {
                max_val += amp * 2.0 * vf;
            }
            vf *= 0.5;
        }

        Self {
            noise_levels,
            amplitudes,
            first_octave,
            lowest_freq_input_factor,
            lowest_freq_value_factor,
            max_value: max_val,
        }
    }

    /// 用于 `BlendedNoise` 的连续倍频构造，直接从给定随机工厂按 `octave_i` 派生
    ///
    /// - `factory`: 位置随机工厂
    /// - `first_octave`: 起始倍频
    /// - `amplitudes`: 各倍频层的振幅列表
    ///
    /// # 返回值
    ///
    /// 构建好的多倍频 Perlin 噪声
    pub fn create_from_factory(
        factory: &XoroshiroPositionalRandomFactory,
        first_octave: i32,
        amplitudes: Vec<f64>,
    ) -> Self {
        let len = amplitudes.len();
        let mut noise_levels = vec![None; len];
        for (i, &amp) in amplitudes.iter().enumerate() {
            if amp != 0.0 {
                let oct_idx = first_octave + i as i32;
                let mut oct_rng = factory.from_hash_of(&format!("octave_{oct_idx}"));
                noise_levels[i] = Some(ImprovedNoise::new(&mut oct_rng));
            }
        }
        let lowest_freq_input_factor = 2.0f64.powi(first_octave);
        let lowest_freq_value_factor = 2.0f64.powi(len as i32 - 1) / (2.0f64.powi(len as i32) - 1.0);
        let mut max_val = 0.0;
        let mut vf = lowest_freq_value_factor;
        for &amp in &amplitudes {
            if amp != 0.0 {
                max_val += amp * 2.0 * vf;
            }
            vf *= 0.5;
        }
        Self {
            noise_levels,
            amplitudes,
            first_octave,
            lowest_freq_input_factor,
            lowest_freq_value_factor,
            max_value: max_val,
        }
    }

    /// 取指定倍频层
    ///
    /// - `index`: 倍频层下标
    ///
    /// # 返回值
    ///
    /// 对应的倍频层；越界或该层振幅为 0 时为 `None`
    pub fn get_octave_noise(&self, index: usize) -> Option<&ImprovedNoise> {
        self.noise_levels.get(index).and_then(|o| o.as_ref())
    }

    /// 标准 3D 采样
    ///
    /// - `x`: 采样 X 坐标
    /// - `y`: 采样 Y 坐标
    /// - `z`: 采样 Z 坐标
    ///
    /// # 返回值
    ///
    /// 各倍频加权求和后的噪声值
    pub fn get_value(&self, x: f64, y: f64, z: f64) -> f64 {
        self.get_value_with_y_scale(x, y, z, 0.0, 0.0, false)
    }

    /// 带可选 `yScale` / `useFixY` 的 3D 采样
    ///
    /// - `x`: 采样 X 坐标
    /// - `y`: 采样 Y 坐标
    /// - `z`: 采样 Z 坐标
    /// - `y_scale`: Y 方向偏移的平滑尺度
    /// - `y_max`: Y 方向偏移上限
    /// - `use_fix_y`: 为真时用该层噪声的反向偏移代替 Y 坐标
    ///
    /// # 返回值
    ///
    /// 各倍频加权求和后的噪声值
    pub fn get_value_with_y_scale(
        &self,
        x: f64,
        y: f64,
        z: f64,
        y_scale: f64,
        y_max: f64,
        use_fix_y: bool,
    ) -> f64 {
        let mut total = 0.0;
        let mut input_f = self.lowest_freq_input_factor;
        let mut value_f = self.lowest_freq_value_factor;

        for (i, level) in self.noise_levels.iter().enumerate() {
            if let Some(noise) = level {
                let sample = noise.noise_with_y_scale(
                    wrap_coord(x * input_f),
                    if use_fix_y {
                        -noise.yo
                    } else {
                        wrap_coord(y * input_f)
                    },
                    wrap_coord(z * input_f),
                    y_scale * input_f,
                    y_max * input_f,
                );
                total += self.amplitudes[i] * sample * value_f;
            }
            input_f *= 2.0;
            value_f *= 0.5;
        }
        let _ = self.first_octave;
        total
    }
}

/// 原版双 Perlin 归一化噪声（对应 `NormalNoise`）
#[derive(Debug, Clone)]
pub struct NormalNoise {
    /// 第一组多倍频噪声
    first: PerlinNoise,
    /// 第二组多倍频噪声
    second: PerlinNoise,
    /// 归一化乘子
    value_factor: f64,
    /// 理论最大绝对值
    pub max_value: f64,
}

impl NormalNoise {
    /// 第二组噪声的输入频率偏移常数（`NormalNoise.INPUT_FACTOR`）
    const INPUT_FACTOR: f64 = 1.018_126_888_217_522_7;

    /// 从随机源与噪声参数（`firstOctave`, `amplitudes`）构造
    ///
    /// - `rng`: 随机源
    /// - `first_octave`: 起始倍频
    /// - `amplitudes`: 各倍频层的振幅列表
    ///
    /// # 返回值
    ///
    /// 构建好的归一化噪声
    pub fn create(rng: &mut XoroshiroRandomSource, first_octave: i32, amplitudes: &[f64]) -> Self {
        let first = PerlinNoise::create(rng, first_octave, amplitudes.to_vec());
        let second = PerlinNoise::create(rng, first_octave, amplitudes.to_vec());

        let mut min_idx = usize::MAX;
        let mut max_idx = 0usize;
        for (idx, &amp) in amplitudes.iter().enumerate() {
            if amp != 0.0 {
                min_idx = min_idx.min(idx);
                max_idx = max_idx.max(idx);
            }
        }
        let span = if min_idx <= max_idx {
            (max_idx - min_idx) as f64
        } else {
            0.0
        };
        let expected_deviation = 0.1 * (1.0 + 1.0 / (span + 1.0));
        let value_factor = (1.0 / 6.0) / expected_deviation;
        let max_value = (first.max_value + second.max_value) * value_factor;

        Self {
            first,
            second,
            value_factor,
            max_value,
        }
    }

    /// 采样归一化噪声值
    ///
    /// - `x`: 采样 X 坐标
    /// - `y`: 采样 Y 坐标
    /// - `z`: 采样 Z 坐标
    ///
    /// # 返回值
    ///
    /// 两组 Perlin 噪声求和后再乘归一化因子的噪声值
    #[inline]
    pub fn get_value(&self, x: f64, y: f64, z: f64) -> f64 {
        let x2 = x * Self::INPUT_FACTOR;
        let y2 = y * Self::INPUT_FACTOR;
        let z2 = z * Self::INPUT_FACTOR;
        (self.first.get_value(x, y, z) + self.second.get_value(x2, y2, z2)) * self.value_factor
    }
}

/// 原版 `BlendedNoise`（对应 `minecraft:old_blended_noise`）
#[derive(Debug, Clone)]
pub struct BlendedNoise {
    min_limit_noise: PerlinNoise,
    max_limit_noise: PerlinNoise,
    main_noise: PerlinNoise,
    xz_multiplier: f64,
    y_multiplier: f64,
    xz_factor: f64,
    y_factor: f64,
    smear_scale_multiplier: f64,
}

impl BlendedNoise {
    /// 按随机源与 JSON 参数构造（固定 16/16/8 个全 1 振幅倍频）
    ///
    /// - `rng`: 随机源
    /// - `xz_scale`: 水平方向的坐标缩放
    /// - `y_scale`: 垂直方向的坐标缩放
    /// - `xz_factor`: 水平采样坐标的除数
    /// - `y_factor`: 垂直采样坐标的除数
    /// - `smear_scale_multiplier`: Y 方向涂抹尺度的倍率
    ///
    /// # 返回值
    ///
    /// 构建好的混合噪声
    pub fn new(
        rng: &mut XoroshiroRandomSource,
        xz_scale: f64,
        y_scale: f64,
        xz_factor: f64,
        y_factor: f64,
        smear_scale_multiplier: f64,
    ) -> Self {
        let min_limit_noise = PerlinNoise::create(rng, -15, vec![1.0; 16]);
        let max_limit_noise = PerlinNoise::create(rng, -15, vec![1.0; 16]);
        let main_noise = PerlinNoise::create(rng, -7, vec![1.0; 8]);
        Self {
            min_limit_noise,
            max_limit_noise,
            main_noise,
            xz_multiplier: 684.412 * xz_scale,
            y_multiplier: 684.412 * y_scale,
            xz_factor,
            y_factor,
            smear_scale_multiplier,
        }
    }

    /// 计算给定坐标的混合 3D 噪声值
    ///
    /// - `x`: 方块 X 坐标
    /// - `y`: 方块 Y 坐标
    /// - `z`: 方块 Z 坐标
    ///
    /// # 返回值
    ///
    /// 经主噪声与上下限噪声混合、归一化后的噪声值
    pub fn compute(&self, x: i32, y: i32, z: i32) -> f64 {
        let fx = (x as f64) * self.xz_multiplier;
        let fy = (y as f64) * self.y_multiplier;
        let fz = (z as f64) * self.xz_multiplier;

        let gx = fx / self.xz_factor;
        let gy = fy / self.y_factor;
        let gz = fz / self.xz_factor;

        let smear = self.y_multiplier * self.smear_scale_multiplier;
        let smear_scaled = smear / self.y_factor;

        let mut main_sum = 0.0;
        let mut factor = 1.0;
        for i in 0..8 {
            if let Some(oct) = self.main_noise.get_octave_noise(i) {
                main_sum += oct.noise_with_y_scale(
                    wrap_coord(gx * factor),
                    wrap_coord(gy * factor),
                    wrap_coord(gz * factor),
                    smear_scaled * factor,
                    gy * factor,
                ) / factor;
            }
            factor /= 2.0;
        }

        let selector = (main_sum / 10.0 + 1.0) / 2.0;
        let use_max = selector >= 1.0;
        let use_min = selector <= 0.0;

        let mut min_sum = 0.0;
        let mut max_sum = 0.0;
        let mut limit_factor = 1.0;
        for i in 0..16 {
            let wx = wrap_coord(fx * limit_factor);
            let wy = wrap_coord(fy * limit_factor);
            let wz = wrap_coord(fz * limit_factor);
            let sm = smear * limit_factor;

            if !use_max && let Some(oct) = self.min_limit_noise.get_octave_noise(i) {
                min_sum += oct.noise_with_y_scale(wx, wy, wz, sm, fy * limit_factor) / limit_factor;
            }
            if !use_min && let Some(oct) = self.max_limit_noise.get_octave_noise(i) {
                max_sum += oct.noise_with_y_scale(wx, wy, wz, sm, fy * limit_factor) / limit_factor;
            }
            limit_factor /= 2.0;
        }

        let clamped = lerp(selector.clamp(0.0, 1.0), min_sum / 512.0, max_sum / 512.0);
        clamped / 128.0
    }
}
