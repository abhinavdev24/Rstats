//! Average CPU and GPU temperature.
//!
//! The sensor keys come from Stats (MIT, see LICENSES.md), which found out what they measure.
//! They differ by chip, and each list covers every variant of its chip, so some never answer.

use super::smc::Smc;

type Key = [u8; 4];
/// Splits a string of four-letter keys.
const fn keys<const N: usize>(s: &str) -> [Key; N] {
    let b = s.as_bytes();
    assert!(b.len() == N * 4);
    let mut out = [[0; 4]; N];
    let mut i = 0;
    while i < N {
        out[i] = [b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]];
        i += 1;
    }
    out
}

static CPU_1: [Key; 10] = keys("Tp09Tp0TTp01Tp05Tp0DTp0HTp0LTp0PTp0XTp0b");
static GPU_1: [Key; 4] = keys("Tg05Tg0DTg0LTg0T");
static CPU_2: [Key; 12] = keys("Tp1hTp1tTp1pTp1lTp01Tp05Tp09Tp0DTp0XTp0bTp0fTp0j");
static GPU_2: [Key; 2] = keys("Tg0fTg0j");
static CPU_3: [Key; 16] = keys("Te05Te0LTe0PTe0STf04Tf09Tf0ATf0BTf0DTf0ETf44Tf49Tf4ATf4BTf4DTf4E");
static GPU_3: [Key; 8] = keys("Tf14Tf18Tf19Tf1ATf24Tf28Tf29Tf2A");
static CPU_4: [Key; 12] = keys("Te05Te0STe09Te0HTp01Tp05Tp09Tp0DTp0VTp0YTp0bTp0e");
static GPU_4: [Key; 10] = keys("Tg0GTg0HTg1UTg1kTg0KTg0LTg0dTg0eTg0jTg0k");
static CPU_5: [Key; 18] = keys("Tp00Tp04Tp08Tp0CTp0GTp0KTp0OTp0RTp0UTp0XTp0aTp0dTp0gTp0jTp0mTp0pTp0uTp0y");
static GPU_5: [Key; 8] = keys("Tg0UTg0XTg0dTg0gTg0jTg1YTg1cTg1g");
static CPU_6: [Key; 18] = keys("Tp0jTp0gTp09Tp07Tp0mTp0LTp0ITp0dTp0ETp0GTp0bTp05Te07Te08Te09Te0cTe0hTe0i");
static GPU_6: [Key; 12] = keys("Tg1eTg0dTg0cTg0bTg1cTg1dTg07Tg1fTg09Tg0aTg1gTg1h");

/// The sensors of one kind that this Mac has.
struct Group {
    keys: &'static [Key],
    /// Size of each key's value, or 0 if it does not exist.
    sizes: [u8; 18],
}
impl Group {
    fn find(smc: &Smc, keys: &'static [Key]) -> Group {
        let mut sizes = [0; 18];
        for (size, key) in sizes.iter_mut().zip(keys) {
            *size = smc.size(key).unwrap_or(0) as u8;
        }
        Group { keys, sizes }
    }
    fn average(&self, smc: &Smc) -> f64 {
        let (mut sum, mut n) = (0.0, 0.0);
        for (key, size) in self.keys.iter().zip(self.sizes) {
            if size == 0 {
                continue;
            }
            // Sensors of cores that are switched off read as nonsense.
            if let Some(t) = smc.read(key, size as u32).filter(|t| (10.0..=120.0).contains(t)) {
                sum += t;
                n += 1.0;
            }
        }
        if n > 0.0 {
            sum / n
        } else {
            0.0
        }
    }
}

pub struct Temperatures {
    smc: Smc,
    cpu: Group,
    gpu: Group,
}
impl Temperatures {
    pub fn open(generation: u32) -> Option<Temperatures> {
        let (cpu, gpu): (&'static [Key], &'static [Key]) = match generation {
            1 => (&CPU_1, &GPU_1),
            2 => (&CPU_2, &GPU_2),
            3 => (&CPU_3, &GPU_3),
            4 => (&CPU_4, &GPU_4),
            5 => (&CPU_5, &GPU_5),
            6 => (&CPU_6, &GPU_6),
            _ => return None,
        };
        let smc = Smc::open()?;
        Some(Temperatures { cpu: Group::find(&smc, cpu), gpu: Group::find(&smc, gpu), smc })
    }
    /// CPU and GPU in Celsius. 0 if none of the sensors answered.
    pub fn read(&self) -> (f64, f64) {
        (self.cpu.average(&self.smc), self.gpu.average(&self.smc))
    }
}
