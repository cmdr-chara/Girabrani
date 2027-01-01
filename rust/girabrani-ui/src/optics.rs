//! What the glass is made of, by the size of a surface. Ported from Blood Glass
//! (https://github.com/cmdr-chara/blood-glass), which measured it on macOS 27.3.1 from
//! screenshots of public glass views.

/// `t` in `glass.wgsl`.
pub(super) type Table = [[f32; 4]; 88];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Material {
    Clear,
    Light,
    Dark,
}

/// Seven curves of big light glass over the brightness behind it: color near and far,
/// grey, fine light, fine color, far light and contrast.
const BIG_LIGHT: [[f32; 11]; 7] = [
    [
        0.9705, 0.97, 0.9713, 0.9755, 0.979, 0.9823, 0.99, 1.0011, 1.0121, 1.0282, 1.0481,
    ],
    [
        0.0866, 0.1148, 0.1428, 0.1709, 0.2007, 0.2375, 0.2862, 0.3488, 0.4218, 0.4973, 0.5729,
    ],
    [
        0.533, 0.5885, 0.642, 0.6964, 0.7466, 0.7966, 0.8442, 0.8887, 0.929, 0.9644, 0.9958,
    ],
    [
        0.0355, 0.0449, 0.0523, 0.0538, 0.0492, 0.0434, 0.0399, 0.0316, 0.0161, -0.0008, -0.0175,
    ],
    [
        0.05, 0.0606, 0.0713, 0.0813, 0.0892, 0.0905, 0.0811, 0.0625, 0.0386, 0.0136, -0.0114,
    ],
    [
        0.0297, 0.0324, 0.0293, 0.0236, 0.0172, 0.0106, 0.0042, -0.0006, 0.003, 0.021, 0.0481,
    ],
    [
        0.081, 0.0732, 0.0664, 0.0625, 0.0611, 0.0606, 0.0587, 0.0517, 0.0384, 0.0238, 0.0093,
    ],
];

/// The same curves for dark glass.
const BIG_DARK: [[f32; 11]; 7] = [
    [
        1.1707, 1.1623, 1.138, 1.0869, 1.0314, 0.9659, 0.8916, 0.8149, 0.7356, 0.6539, 0.5717,
    ],
    [
        0.3832, 0.3075, 0.2319, 0.1666, 0.12, 0.0874, 0.0625, 0.0434, 0.0297, 0.0186, 0.008,
    ],
    [
        0.1266, 0.2008, 0.2814, 0.3494, 0.4098, 0.4532, 0.4847, 0.5016, 0.5055, 0.4983, 0.4761,
    ],
    [
        0.132, 0.1127, 0.0929, 0.0723, 0.0541, 0.0372, 0.0228, 0.0106, 0.0006, -0.007, -0.0134,
    ],
    [
        0.2113, 0.1884, 0.1654, 0.1412, 0.1165, 0.0955, 0.0786, 0.0614, 0.0423, 0.0227, 0.0031,
    ],
    [
        0.1895, 0.1357, 0.091, 0.0606, 0.0422, 0.0316, 0.0258, 0.0221, 0.0187, 0.0155, 0.0144,
    ],
    [
        -0.2467, -0.2062, -0.1655, -0.1242, -0.0857, -0.0546, -0.031, -0.0123, 0.004, 0.0208,
        0.0382,
    ],
];

/// Color weights of small light glass, one row per channel.
const SMALL_LIGHT: [[f32; 29]; 3] = [
    [
        0.51995, 0.22077, -0.08011, -0.01466, 0.66889, -0.23346, -0.04967, 0.87786, -0.32381,
        -0.02628, -0.04523, -0.01167, -0.02165, -0.05034, 0.05061, -0.04115, 0.08002, -0.00327,
        0.00952, -0.05152, -0.03168, 0.0679, -0.00481, 0.0625, -0.02715, -0.03303, 0.35157,
        -0.21901, 0.04905,
    ],
    [
        0.51962, -0.03237, 0.16957, -0.01059, -0.08179, 0.50487, -0.02243, -0.10545, 0.63056,
        -0.02944, 0.01474, -0.01669, -0.00613, -0.00011, -0.02413, 0.01354, -0.01007, 0.00743,
        -0.00004, 0.01811, -0.00756, -0.0337, 0.0083, 0.00057, 0.01915, -0.00709, -0.01608,
        0.18461, 0.01255,
    ],
    [
        0.51929, -0.02418, -0.08615, 0.2366, -0.07021, -0.23696, 0.6923, -0.08972, -0.31375,
        0.93443, -0.0222, -0.01462, 0.00722, 0.03876, -0.06276, -0.06838, 0.0128, -0.01097,
        0.02777, -0.03339, 0.05208, 0.0095, 0.09211, 0.01699, -0.08348, -0.01575, -0.05449,
        -0.13019, 0.36467,
    ],
];

/// Color weights of small dark glass, one row per channel.
const SMALL_DARK: [[f32; 29]; 3] = [
    [
        0.12485, 0.28502, -0.08643, -0.01503, 0.47509, -0.15387, -0.01418, 1.22873, -0.23083,
        -0.04451, -0.04581, -0.00214, 0.05925, -0.2698, 0.01795, -0.03208, -0.01583, 0.0236,
        -0.03522, -0.01096, -0.02237, -0.02447, -0.00834, 0.00363, -0.00594, 0.01356, -0.39799,
        0.1706, -0.06408,
    ],
    [
        0.12544, -0.02788, 0.21595, -0.00427, -0.05012, 0.34012, 0.00116, -0.05201, 1.06964,
        -0.0368, -0.03612, -0.24909, 0.03339, -0.08145, -0.02236, 0.00937, 0.01921, -0.023,
        -0.02188, 0.01327, 0.00496, -0.01497, -0.00283, -0.0093, 0.00356, -0.00456, -0.04454,
        -0.21506, -0.03623,
    ],
    [
        0.12508, -0.03618, -0.08015, 0.29887, -0.06919, -0.14383, 0.51578, -0.08564, -0.24625,
        1.26317, 0.0545, 0.0452, -0.02576, -0.01422, -0.22132, -0.05281, -0.03152, -0.01153,
        0.04547, 0.00023, 0.00254, 0.02118, -0.03787, -0.05762, -0.05543, 0.00556, -0.10373,
        0.23219, -0.41297,
    ],
];

/// Light along the rim of clear glass: edge directions from side to top, then depths.
const CLEAR_RIM: [[f32; 16]; 17] = [
    [
        0.046, 0.135, -0.02, 0.021, 0.041, 0.061, -0.001, 0.093, 0.033, -0.002, 0., 0., 0., 0., 0.,
        0.,
    ],
    [
        -0.014, -0.118, -0.081, -0.042, 0.033, 0.058, 0.067, 0.055, 0., -0.002, 0., 0., 0., 0., 0.,
        0.,
    ],
    [
        0., -0.003, -0.022, 0.016, 0.101, 0.128, 0.132, 0.091, 0.029, -0.005, 0.002, 0., 0., 0.,
        0., 0.,
    ],
    [
        -0.005, -0.056, 0.022, 0.093, 0.174, 0.222, 0.188, 0.119, 0.008, 0.001, 0.003, 0.002,
        0.002, 0.001, 0.001, 0.,
    ],
    [
        -0.004, -0.028, 0.026, 0.115, 0.17, 0.269, 0.214, 0.171, 0.013, 0.013, 0.009, 0.011, 0.009,
        0.008, 0.005, 0.,
    ],
    [
        -0.011, -0.026, 0.059, 0.132, 0.253, 0.31, 0.267, 0.203, 0.036, 0.03, 0.027, 0.023, 0.021,
        0.015, 0.012, 0.,
    ],
    [
        0.003, -0.035, 0.07, 0.155, 0.306, 0.372, 0.31, 0.236, 0.058, 0.044, 0.042, 0.038, 0.034,
        0.026, 0.017, 0.003,
    ],
    [
        -0.003, -0.028, 0.052, 0.187, 0.33, 0.423, 0.341, 0.292, 0.08, 0.063, 0.065, 0.051, 0.048,
        0.033, 0.021, 0.,
    ],
    [
        0.005, 0., 0.079, 0.216, 0.382, 0.454, 0.44, 0.328, 0.14, 0.096, 0.099, 0.074, 0.064,
        0.043, 0.027, 0.003,
    ],
    [
        0.021, 0.013, 0.132, 0.281, 0.496, 0.512, 0.533, 0.383, 0.174, 0.126, 0.136, 0.102, 0.085,
        0.054, 0.032, 0.,
    ],
    [
        0., -0.037, -0.008, 0.076, 0.263, 0.321, 0.41, 0.364, 0.212, 0.1, 0.087, 0.072, 0.062,
        0.043, 0.025, 0.006,
    ],
    [
        0.014, 0.01, 0.012, 0.221, 0.428, 0.576, 0.5, 0.448, 0.219, 0.146, 0.117, 0.12, 0.081,
        0.055, 0.031, 0.005,
    ],
    [
        0.002, -0.028, 0.054, 0.154, 0.357, 0.469, 0.677, 0.438, 0.231, 0.172, 0.161, 0.098, 0.093,
        0.055, 0.032, 0.007,
    ],
    [
        0., -0.006, -0.052, 0.174, 0.425, 0.455, 0.535, 0.6, 0.236, 0.145, 0.165, 0.112, 0.098,
        0.058, 0.034, 0.004,
    ],
    [
        0., -0.005, -0.019, -0.006, 0.335, 0.616, 0.582, 0.618, 0.327, 0.157, 0.161, 0.134, 0.096,
        0.063, 0.034, 0.006,
    ],
    [
        0.004, -0.003, 0.007, 0.055, 0.227, 0.487, 0.489, 0.511, 0.409, 0.215, 0.169, 0.135, 0.104,
        0.063, 0.038, 0.006,
    ],
    [
        0.01, 0.003, 0.005, 0.117, 0.35, 0.542, 0.915, 0.588, 0.326, 0.247, 0.212, 0.151, 0.123,
        0.076, 0.035, 0.01,
    ],
];

/// The directions and depths `CLEAR_RIM` was measured at.
const RIM_SIDES: [f32; 17] = [
    1., 0.9781, 0.9272, 0.848, 0.766, 0.682, 0.5878, 0.5, 0.4226, 0.3584, 0.2924, 0.2334, 0.1822,
    0.1392, 0.0958, 0.0558, 0.,
];
const RIM_DEPTHS: [f32; 16] = [
    -1., -0.75, -0.5, -0.25, 0., 0.25, 0.5, 0.75, 1., 1.25, 1.5, 2., 2.5, 3.5, 5., 7.,
];

/// Edge directions from side to top, and what changes along them.
const TURNS: [f32; 9] = [0., 0.2, 0.383, 0.55, 0.707, 0.83, 0.924, 0.97, 1.];
const UPRIGHT: [f32; 9] = [0.05, 0.337, 0.368, 0.469, 0.598, 0.721, 0.874, 0.921, 0.992];
const LIT_LIGHT: [f32; 9] = [
    -0.003, -0.108, -0.153, -0.277, -0.242, -0.03, 0.18, 0.134, 0.749,
];
const LIT_DARK: [f32; 9] = [0.015, -0.029, 0.021, 0.05, 0.109, 0.173, 0.25, 0.192, 0.769];
/// Rim light of regular glass by whole points of depth.
const RIM_FALL: [f32; 9] = [1., 0.25, 0.16, 0.1, 0.07, 0.04, 0., 0., 0.];
/// Dark glass deepens its outline over a bright page.
const DEEPEN: [f32; 12] = [
    1., 0.86, 0.74, 0.65, 0.59, 0.51, 0.43, 0.365, 0.33, 0.31, 0.31, 0.31,
];

impl Material {
    pub const ALL: [Self; 3] = [Self::Clear, Self::Light, Self::Dark];

    pub fn of(tone: f32) -> Self {
        if tone == 0. {
            Self::Clear
        } else if tone > 0. {
            Self::Light
        } else {
            Self::Dark
        }
    }

    pub fn table(self) -> Table {
        let mut table = [[0.; 4]; 88];
        let lit = match self {
            Self::Dark => LIT_DARK,
            _ => LIT_LIGHT,
        };
        for i in 0..9 {
            table[i] = [TURNS[i], UPRIGHT[i], lit[i], RIM_FALL[i]];
        }
        let (small, big) = match self {
            Self::Clear => {
                let rim = CLEAR_RIM.as_flattened().iter().copied();
                pack(&mut table[9..14], RIM_SIDES);
                pack(&mut table[14..18], RIM_DEPTHS);
                pack(&mut table[18..86], rim);
                return table;
            }
            Self::Light => (&SMALL_LIGHT, &BIG_LIGHT),
            Self::Dark => (&SMALL_DARK, &BIG_DARK),
        };
        for (slot, deepen) in table[9..21].iter_mut().zip(DEEPEN) {
            slot[0] = deepen;
        }
        for (i, slot) in table[21..48].iter_mut().enumerate() {
            for (value, channel) in slot.iter_mut().zip(small) {
                // The shader measures contrast in brightness, so its three weights are one.
                *value = if i == 26 {
                    channel[26..].iter().sum()
                } else {
                    channel[i]
                };
            }
        }
        for level in 0..11 {
            for curve in 0..7 {
                table[48 + level * 2 + curve / 4][curve % 4] = big[curve][level];
            }
        }
        table
    }

    /// Everything that depends on the shorter side of a surface, in points.
    pub fn measures(self, side: f32) -> Measures {
        let grown = ((side - 56.) / 104.).clamp(0., 1.);
        let mut m = Measures {
            push: (0.495 * side).min(60.),
            reach: (0.26 * side).min(20.),
            share: 0.,
            shade: 0.,
            sharp: 0.9,
            close: 9.,
            far: 19.,
            shadow: [4. * (0.375 + 3.8 * grown), (0.126 * grown).max(0.009)],
            outline: if side >= 160. { 0.66 } else { 0.5 },
            deepen: 0.,
        };
        match self {
            Self::Clear => {
                m.push = (0.65 * side).min(60.);
                m.reach = (0.36 * side).min(20.);
                m.close = 4.47;
                m.shadow[1] = 0.;
                m.outline = 0.5;
            }
            Self::Light => {
                let far = grown * (0.5 + 0.5 * grown * grown);
                m.share = grown;
                m.close = lerp(9., 14., grown);
                m.far = lerp(19., 60., far);
            }
            Self::Dark => {
                m.share = by_size([0., 0.35, 0.6, 0.75, 0.9, 1.], side);
                m.shade = by_size([0., 0.4, 0.9, 1., 1., 1.], side) - m.share;
                m.sharp = lerp(0.6, 0.5, m.share);
                m.close = lerp(12., 14., m.share);
                m.far = lerp(30., 60., by_size([0., 0., 0., 0.1, 0.25, 1.], side));
                m.shadow[1] = (0.19 * grown).max(0.009);
                m.deepen = by_size([0.76, 0.77, 1., 1.03, 1.06, 1.06], side);
            }
        }
        m
    }
}

/// Platform default for controls outside Liquid Glass.
pub(super) const PHONE: bool = cfg!(any(target_os = "ios", target_os = "android"));

/// The table of `bubble.wgsl`: how the lens of a held switch or slider bends and lights the
/// page, by depth in points.
#[expect(clippy::approx_constant, reason = "a measured width, not pi")]
pub(super) fn bubble(slider: bool, phone: bool) -> Table {
    let mut table = [[0.; 4]; 88];
    let (depths, push, shine, rest) = if phone {
        phone_bubble(slider)
    } else if slider {
        (
            [
                0., 1., 2., 3., 4., 5., 6., 7., 8., 10., 13.5, 14.5, 15.5, 16.5, 17.5, 18.5,
            ],
            [
                0., -5.55, -2.94, -1.39, -0.49, 0., 0., 0., 0., 0., 0.82, 0.82, 0.82, 0.82, 0.82,
                0.82,
            ],
            [0.1349, 0.0412, 0.0343, 0.026, 0.0202, 0.0167, 0.011, 0.008],
            [
                // Edge light on the sides and over white, then gain and lift.
                [0.022, 0.673, 0.914, 0.084],
                // Vividness, then how wide the shadow is, how far it falls and its inset.
                [1.119, 3.28, 8.24, 3.33],
                // Shadow on top, the outline on top and on the sides, how square the ends are.
                [0.132, 0.12, 0.189, 2.14],
                // Shadow in light and dark, the height this was measured at, color split.
                [0.073, 0.201, 27., 0.],
                [0.; 4],
            ],
        )
    } else {
        (
            [
                0., 1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 12., 14., 17., 20., 24.,
            ],
            [
                0., -1.68, 6.2, 4.7, 5.79, 6.71, 6.33, 5.85, 5.38, 5.15, 4.74, 4.2, 3.55, 2.88,
                2.21, 1.94,
            ],
            [
                0.1241, 0.038, 0.0259, 0.0205, 0.0141, 0.0057, 0.003, -0.0012,
            ],
            [
                [-0.307, 0.39, 1.001, 0.],
                [1., 3.14, 5.92, 0.73],
                [0.313, 0.115, 0.169, 2.075],
                [0.041, 0.042, 48., 1.],
                [0.; 4],
            ],
        )
    };
    pack(&mut table[..4], depths);
    pack(&mut table[4..8], push);
    pack(&mut table[8..10], shine);
    table[10..15].copy_from_slice(&rest);
    table
}

/// The same lens on iOS 27.3, where it splits no colors and its outline is softer.
#[expect(
    clippy::approx_constant,
    reason = "0.318 is the measured lens coefficient"
)]
fn phone_bubble(slider: bool) -> ([f32; 16], [f32; 16], [f32; 8], [[f32; 4]; 5]) {
    if slider {
        (
            [
                0., 1., 2., 3., 4., 5., 6., 7., 8., 10., 13.5, 14.5, 15.5, 16.5, 17.5, 18.5,
            ],
            [
                0., -3.89, -1.89, -0.82, -0.22, 0., 0., 0., 0., 0., 0., 0.82, 0.82, 0.82, 0.82,
                0.82,
            ],
            [0.0321, 0.0129, 0.0045, 0.0002, -0.0043, -0.0012, 0., 0.],
            [
                [-0.284, 0.575, 0.898, 0.096],
                [1.115, 3.339, 7.879, 2.671],
                [0.12, 0.318, 0.413, 2.008],
                [0.081, 0.202, 27., 0.],
                // How far the outline fades in, then the glint inside it: amount, width, depth.
                [0.461, 0.182, 0.411, 1.049],
            ],
        )
    } else {
        (
            [
                0., 1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 12., 14., 17., 20., 24.,
            ],
            [
                0., 0.09, -0.04, 0.87, 1.94, 2.97, 3.82, 3.96, 4.17, 4.11, 4.05, 3.71, 3.12, 2.42,
                2.32, 0.42,
            ],
            [
                -0.1231, 0.0402, 0.0228, 0.0163, 0.01, 0.0043, 0.0008, -0.0021,
            ],
            [
                [-0.571, 0.732, 0.899, 0.097],
                [1.11, 3.221, 6.34, 1.231],
                [0.437, 0.185, 0.424, 2.024],
                [0.076, 0.19, 48., 0.],
                [0.635, 0.359, 0.51, 1.076],
            ],
        )
    }
}

pub(super) struct Measures {
    /// How far the lens throws the view, and how deep the bent edge is.
    pub push: f32,
    pub reach: f32,
    /// How much of the big glass shows, and how much of its shade is added early.
    pub share: f32,
    pub shade: f32,
    /// Radii of the fine view, the frost and the far light.
    pub sharp: f32,
    pub close: f32,
    pub far: f32,
    /// Softness and strength.
    pub shadow: [f32; 2],
    pub outline: f32,
    pub deepen: f32,
}

fn pack(slots: &mut [[f32; 4]], values: impl IntoIterator<Item = f32>) {
    for (slot, value) in slots.as_flattened_mut().iter_mut().zip(values) {
        *slot = value;
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// A measure of dark glass by its shorter side, from 64 to 160 points.
fn by_size(values: [f32; 6], side: f32) -> f32 {
    const SIDES: [f32; 6] = [64., 80., 100., 120., 140., 160.];
    let i = SIDES[1..5].partition_point(|&at| at < side);
    let t = (side - SIDES[i]) / (SIDES[i + 1] - SIDES[i]);
    lerp(values[i], values[i + 1], t.clamp(0., 1.))
}
