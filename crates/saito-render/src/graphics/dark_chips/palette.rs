//! Select material-specific ramps by the source hue, then preserve shading
//! within each material using the original picture's brightness.
use super::{Color, amount, brightness, mix, ramp, rgb, shade, smooth};

pub(super) fn cannon(p @ [r, g, b]: Color, x: f64, y: f64) -> Color {
    let v = brightness(p);
    let bg = ramp(
        v,
        &[(0., 0x421846), (85., 0x712293), (148., 0x9137a4), (190., 0xbd69b3), (204., 0xc595d0), (253., 0xfff6ff)],
    );
    let green = ramp(
        v,
        &[(0., 0x231729), (52., 0x4f294f), (70., 0x703064), (128., 0xbf599d), (178., 0xe386d4), (240., 0xffdcf1)],
    );
    let metal = ramp(v, &[(0., 0x251628), (72., 0x882a55), (140., 0xdb6c8b), (180., 0xffb7a5), (250., 0xfff7df)]);
    if x > 199. && b < g + 15. && b < r + 92. && v < 243. {
        let chroma = r.max(g).max(b) - r.min(g).min(b);
        if y > 399. && x > 349. && b < g + 2. && chroma < 59. {
            return p;
        }
        if g > r && b > r + 10. && x > 461. {
            return mix(green, bg, smooth(b, 65., 156.));
        }
        if r > g && g < 18. && r > 120. {
            return p;
        }
        return mix(green, metal, smooth(r - g, -4., 22.));
    }
    bg
}

pub(super) fn bomb(p @ [_, g, b]: Color, x: f64, y: f64) -> Color {
    let v = brightness(p);
    let bg = ramp(
        v,
        &[(5., 0x182341), (66., 0x38467b), (85., 0x5d6588), (132., 0x9ab6b7), (158., 0xc7d1c6), (188., 0x81919e), (225., 0x396c84), (255., 0xe1e9f1)],
    );
    let mut ball = ramp(
        v,
        &[
            (0., 0x26182a),
            (23., 0x342132),
            (52., 0x301e30),
            (78., 0x382332),
            (102., 0x603c48),
            (136., 0x785059),
            (181., 0xaf9eaa),
            (235., 0xe7becd),
            (255., 0xffefef),
        ],
    );
    let d = (x - 205.).hypot(y - 193.);
    ball = mix(
        ball,
        ramp(v, &[(28., 0x302030), (96., 0x84657a), (172., 0xafadce), (220., 0xd7bcdc), (255., 0xfff2ff)]),
        smooth(g - b, -10., 9.),
    );
    if y < 164. && x < 249. {
        ball = mix(
            ball,
            ramp(v, &[(143., 0x694252), (183., 0x958fbd), (210., 0xa09bc6), (237., 0xe1b7d4), (255., 0xffdeee)]),
            smooth(v, 116., 176.),
        );
    }
    if d > 147. {
        ball = ramp(
            d,
            &[(147., 0x674052), (149., 0x965e6a), (151., 0x9a7485), (154., 0xffe3ef), (156., 0xeab8d4), (158., 0x9c7997)],
        );
    }
    mix(bg, ball, smooth(d, 162., 157.))
}

pub(super) fn vulcan(p @ [r, _, b]: Color, _: f64, _: f64) -> Color {
    let v = brightness(p);
    let neutral = ramp(
        v,
        &[(0., 0x291729), (42., 0x371f39), (87., 0x5b426e), (115., 0x815497), (155., 0x9962a6), (190., 0xb58ac1), (225., 0xe5d5ef), (255., 0xffffff)],
    );
    let orange = ramp(
        v,
        &[(0., 0x251224), (59., 0x662857), (108., 0x8b3e75), (149., 0xbf5d90), (193., 0xe583be), (239., 0xf9cce3)],
    );
    let blue = ramp(
        v,
        &[(0., 0x181431), (60., 0x313969), (104., 0x665fa3), (152., 0x8e8ebe), (211., 0xe4d4f4), (255., 0xffffff)],
    );
    mix(mix(neutral, orange, smooth(r - b, 7., 73.)), blue, smooth(b - r, 32., 70.))
}

pub(super) fn spreader(p @ [r, g, b]: Color, x: f64, _: f64) -> Color {
    let v = brightness(p);
    let base = ramp(
        v,
        &[(0., 0x1c1029), (34., 0x34204c), (65., 0x553665), (104., 0x875bb9), (163., 0xb194d1), (221., 0xc1c6ef), (255., 0xfffaff)],
    );
    let mut fire = ramp(
        v,
        &[(0., 0x35152c), (87., 0x96466d), (153., 0xc77baa), (204., 0xefabc8), (243., 0xfbdcf2), (255., 0xfffbff)],
    );
    if x > 219. && r - b > 20. && g < r * 0.43 {
        fire = shade(0x45142c, 0xc62340, amount(r, 23., 209.));
    }
    mix(base, fire, smooth(r - b, 0., 45.))
}

pub(super) fn stage(p: Color, x: f64, y: f64) -> Color {
    let v = brightness(p);
    let floor = ramp(
        v,
        &[(0., 0x421f44), (120., 0x76396e), (216., 0x9f629f), (242., 0xaf76af), (247., 0xc995ce), (254., 0xf8e9f8)],
    );
    let sky = ramp(
        v,
        &[(0., 0x20132a), (144., 0x322235), (168., 0x58354f), (210., 0x8e6f9d), (235., 0xc496cf), (255., 0xffedff)],
    );
    mix(floor, sky, smooth(98. - x * 0.102 - y, -2., 2.))
}

pub(super) fn lance(p @ [r, g, b]: Color, x: f64, _: f64) -> Color {
    let v = brightness(p);
    let red = ramp(
        v,
        &[(0., 0x1c0b20), (53., 0x320e38), (81., 0x610263), (114., 0x8a287e), (150., 0x9e558f), (200., 0xadacd9), (250., 0xfff5f3)],
    );
    let bamboo = ramp(
        v,
        &[(0., 0x1e0c2c), (50., 0x44214a), (85., 0x593479), (128., 0x595595), (167., 0x8788b7), (221., 0xd8bce2), (255., 0xf7f2ff)],
    );
    let ground = ramp(
        v,
        &[(0., 0x3d2946), (109., 0x715371), (142., 0x866583), (178., 0xb39ac5), (200., 0xceabe1), (255., 0xf9edff)],
    );
    if x > 300. && x < 390. && r > 180. && g > 139. && b < 100. {
        return shade(0xff93a7, 0xffffcc, amount(g, 130., 240.));
    }
    mix(
        mix(red, bamboo, smooth(g - r, -12., 17.)),
        ground,
        smooth(b - g, -26., 1.) * smooth(g - r, 14., 52.),
    )
}

pub(super) fn circle(p @ [r, g, b]: Color, _: f64, _: f64) -> Color {
    let v = brightness(p);
    let bot = ramp(
        v,
        &[(0., 0x18042e), (30., 0x270745), (55., 0x350668), (115., 0x6b319d), (166., 0x9e65d0), (235., 0xcf94ff), (255., 0xfff7ff)],
    );
    let bg = ramp(v, &[(0., 0x180820), (68., 0x321339), (129., 0x503269), (211., 0xa37abf), (251., 0xf6d9ff)]);
    let floor = ramp(
        v,
        &[(0., 0x221031), (106., 0x502c5a), (168., 0x774f7f), (211., 0x9e7aa0), (234., 0xc2a8c2), (255., 0xe0c9db)],
    );
    mix(mix(bot, bg, smooth(g - r, 9., 23.)), floor, smooth(r - b, 12., 56.))
}

pub(super) fn drill(p @ [r, g, b]: Color, _: f64, _: f64) -> Color {
    let v = brightness(p);
    let drill = ramp(
        v,
        &[(0., 0x0d0d34), (42., 0x29296a), (80., 0x514e90), (119., 0x7872b6), (186., 0xb3ace8), (249., 0xf2efff)],
    );
    let bg = ramp(
        v,
        &[(0., 0x242459), (83., 0x33549f), (144., 0x7b7bd6), (194., 0xaaaaff), (235., 0xd9e6ff), (255., 0xf3f4ff)],
    );
    let hand = ramp(
        v,
        &[(0., 0x1c153c), (75., 0x574e70), (125., 0x827d8a), (184., 0xadadb9), (230., 0xe1e1ee), (255., 0xffffff)],
    );
    if r > g + 40. && b > g - 10. {
        return shade(0x26205a, 0x6270d3, amount(v, 25., 158.));
    }
    mix(mix(drill, bg, smooth(b - r, 3., 32.)), hand, smooth(r - b, 24., 50.))
}

pub(super) fn invisible(p @ [r, g, b]: Color, _: f64, _: f64) -> Color {
    let v = brightness(p);
    let gray = ramp(
        v,
        &[(0., 0x1e1c21), (57., 0x403d43), (111., 0x605e62), (151., 0x7d7c7e), (207., 0xbab8b9), (255., 0xfaf8fa)],
    );
    let blue = ramp(v, &[(0., 0x231328), (46., 0x48354c), (101., 0x655786), (169., 0x998ca4), (240., 0xdfdbe6)]);
    let skin = ramp(
        v,
        &[(0., 0x281528), (52., 0x5d2653), (122., 0x855477), (184., 0xa6959a), (219., 0xbba9b5), (255., 0xf8efee)],
    );
    if g >= r && g > b {
        return shade(0x121217, 0xfdfbff, smooth(v, -24., 265.));
    }
    mix(mix(gray, blue, smooth(b - r, 4., 45.)), skin, smooth(r - b, 5., 38.))
}

// The three Asteroid pictures share outlines. The robe turns purple in the
// second and cyan in the third, separating it from the rocks and flames.
pub(super) fn meteor(a @ [r, g, b]: Color, [mr, mg, mb]: Color, [cr, _, cb]: Color, x: f64, y: f64) -> Color {
    let v = brightness(a);
    let bg = ramp(
        v,
        &[(0., 0x080f28), (48., 0x162039), (100., 0x1d435c), (142., 0x416288), (192., 0x81a1b6), (244., 0xc8e6ee)],
    );
    let cloth = smooth(mb - mg, 39., 68.) * smooth(cb - cr, 23., 69.);
    let flame = smooth(mb - mg, 60., 108.) * smooth(r - b, 22., 112.) * smooth(mr, 120., 180.);
    let head = smooth(y, 240., 216.) * smooth(x, 181., 201.) * smooth(x, 398., 370.) * smooth(y, 68., 79.);
    let core = head * smooth(g, 160., 214.) * smooth(mb - mg, 5., 18.) * smooth(g - b, 9., 17.) * smooth(g - mg, -2., 5.);
    let hero = cloth.max(head * flame).max(core);
    let robe = ramp(
        v,
        &[(0., 0x0b0a35), (32., 0x393163), (85., 0x58478c), (100., 0x62509c), (135., 0x9071b9), (160., 0x9776c3)],
    );
    let fire = ramp(
        g,
        &[
            (0., 0x000031),
            (60., 0x493378),
            (105., 0x67428e),
            (139., 0x80539c),
            (180., 0x926ebf),
            (204., 0xb8a8eb),
            (219., 0xd0e5fa),
            (236., 0xe6fdff),
        ],
    );
    let fire = mix(rgb(0x000031), fire, smooth(r, 6., 182.));
    let mut result = mix(bg, mix(robe, fire, head), hero);
    if g > r + 4. {
        result = shade(0x1d2967, 0x69559e, amount(v, 51., 139.));
    }
    if x < 180. && y < 105. {
        let mut crystal = smooth(mg - mr, 2., 22.) * smooth(b - r, 1., 18.);
        if (x - 120.).hypot(y - 41.) < 32. {
            crystal = crystal.max(smooth(v, 205., 238.));
        }
        result = mix(
            result,
            ramp(
                v,
                &[(0., 0x0c1133), (68., 0x313674), (104., 0x5d5eb2), (186., 0x9896db), (231., 0xd6d7ff), (255., 0xfaffff)],
            ),
            crystal,
        );
    }
    if y > 130. && y < 380. && (x - (104. + 0.352 * y)).abs() < 12. && r >= g && b >= g {
        result = mix(
            result,
            ramp(v, &[(0., 0x0a1036), (88., 0x373565), (188., 0x8c8ac7)]),
            smooth((r - g).abs(), 27., 16.),
        );
    }
    if x > 201. && x < 298. && y > 123. && y < 206. && r < 100. {
        result = mix(rgb(0x000031), result, amount(r, 2., 100.));
    }
    if r < 5. && g < 5. && b < 5. {
        return rgb(0x05052c);
    }
    result
}

pub(super) fn thunder(p @ [r, g, b]: Color, x: f64, y: f64) -> Color {
    let v = brightness(p);
    let bg = ramp(
        v,
        &[(0., 0x231f23), (36., 0x32292b), (69., 0x564c4b), (88., 0x706865), (142., 0x9c9395), (183., 0xc6bdbc), (227., 0xf2ebe2), (255., 0xfff8f8)],
    );
    let mut body = ramp(
        v,
        &[(0., 0x161029), (43., 0x35324c), (64., 0x544c6b), (87., 0x605693), (117., 0x8d82aa), (157., 0xb3aace), (255., 0xf3e2ff)],
    );
    if ((x - 236.) / 1.08).hypot(y - 259.) < 63. && y < 286. - 0.0055 * (x - 214.) * (x - 214.) && g > 74. && (r - g).abs() < 19. && b < g + 15. {
        body = mix(
            body,
            ramp(v, &[(51., 0x5d5167), (92., 0x776042), (118., 0xb5a574), (166., 0xe1cdb0)]),
            smooth(v, 75., 92.),
        );
    }
    if y > 342. && v < 164. {
        body = mix(
            body,
            ramp(v, &[(0., 0x36243f), (54., 0x524750), (93., 0x91778c), (141., 0xdcc3cd)]),
            smooth(y, 342., 366.),
        );
    }
    mix(body, bg, smooth(r - g, 9., 27.))
}

pub(super) fn tornado(p @ [r, g, _]: Color, _: f64, _: f64) -> Color {
    let v = brightness(p);
    let c = ramp(
        v,
        &[
            (0., 0x221337),
            (40., 0x361653),
            (63., 0x4b1c73),
            (77., 0x45478c),
            (103., 0x6b5a9e),
            (136., 0x837dda),
            (181., 0xc3baf0),
            (235., 0xe9d8ff),
            (255., 0xf8ecff),
        ],
    );
    let mint = ramp(
        v,
        &[
            (0., 0x211331),
            (75., 0x422351),
            (123., 0x5a4285),
            (157., 0x73428c),
            (174., 0x926fbc),
            (190., 0xb798d8),
            (217., 0xe1bcfa),
            (253., 0xffeeff),
        ],
    );
    mix(c, mint, smooth(g - r, 2., 38.))
}

pub(super) fn wide(p @ [r, g, b]: Color, _: f64, _: f64) -> Color {
    let v = brightness(p);
    let c = ramp(
        v,
        &[(0., 0x211831), (33., 0x312036), (54., 0x41264b), (98., 0x655575), (172., 0xa696bd), (236., 0xd8d9e2), (255., 0xf7f7fa)],
    );
    let blue = ramp(
        v,
        &[(0., 0x221939), (58., 0x43426a), (99., 0x5e5c84), (154., 0x908db7), (223., 0xb2b1d9), (255., 0xecf1f1)],
    );
    let wave = ramp(v, &[(0., 0x2e2342), (104., 0x586784), (154., 0x7c8da6), (196., 0xa9b3c8), (245., 0xd4dde7)]);
    let wing = ramp(v, &[(0., 0x261a35), (118., 0x48405e), (175., 0x697797), (204., 0x7f8aa3), (250., 0xd7dde3)]);
    if g > r + 7. && g > b + 6. {
        return wing;
    }
    if b > r && b >= g - 1. {
        return mix(blue, wave, smooth(g - r, 21., 57.) * smooth(g - b, -75., -4.));
    }
    if r - g > 45. && g < 87. {
        return shade(0x392322, 0x583b6b, amount(v, 41., 97.));
    }
    c
}

pub(super) fn sonic(p @ [r, g, b]: Color, x: f64, y: f64) -> Color {
    let v = brightness(p);
    let mic = ramp(
        v,
        &[(0., 0x110f25), (44., 0x1d1b35), (82., 0x292947), (134., 0x35436a), (165., 0x495974), (193., 0x616f8c), (224., 0xaeaac9), (255., 0xf4f3ff)],
    );
    let pastel = ramp(
        v,
        &[(0., 0x2f2332), (55., 0x624a5d), (92., 0x885c7a), (151., 0xb082a8), (220., 0xece0f1), (255., 0xfff6ff)],
    );
    if x < 112. && y < 155. && r > b + 74. && g > 75. {
        return shade(0x455481, 0xb0dbe9, amount(v, 75., 213.));
    }
    if y > 352. && x > 171. && x < 350. && r > g + 38. && b < r - 65. {
        return shade(0x302450, 0x9c7bac, amount(v, 56., 146.));
    }
    let body = if v < 56. { 1. } else { smooth(r, 159., 80.) * smooth(g - r, -50., 3.) };
    mix(pastel, mic, body)
}
