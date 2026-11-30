//! Whole counts from population ratios, such as how many elites 10 % of 500 is.

/// How a share of a population becomes a whole count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rounding {
    /// To the nearest count, halves up.
    Nearest,
    Up,
}

/// `ratio` of `count`, as a whole number.
///
/// The ratio is read as the shortest decimal that parses back to the same `f32`,
/// which is the value the user wrote. Multiplying in binary floating point instead
/// is off by one for some sizes: 0.09 is stored as 0.090000004, so 9 % of 300
/// rounds up to 28 rather than 27, and 0.13 is stored as 0.12999999, so 13 % of 450
/// rounds to 58 rather than 59.
pub(super) fn share_of(count: usize, ratio: f32, rounding: Rounding) -> usize {
    scaled_share_of(count, ratio, (1, 1), rounding)
}

/// [`share_of`] for `ratio` times an exact fraction `scale`, given as
/// `(numerator, denominator)`, so the scaling adds no rounding of its own.
pub(super) fn scaled_share_of(
    count: usize,
    ratio: f32,
    (scale_numerator, scale_denominator): (u128, u128),
    rounding: Rounding,
) -> usize {
    if count == 0 || ratio <= 0.0 || !ratio.is_finite() {
        return 0;
    }
    decimal_fraction(ratio)
        .and_then(|(numerator, denominator)| {
            let product = u128::try_from(count)
                .ok()?
                .checked_mul(numerator)?
                .checked_mul(scale_numerator)?;
            let denominator = denominator.checked_mul(scale_denominator)?;
            let whole = match rounding {
                Rounding::Up => product.div_ceil(denominator),
                Rounding::Nearest => {
                    product.checked_mul(2)?.checked_add(denominator)?
                        / denominator.checked_mul(2)?
                }
            };
            usize::try_from(whole).ok()
        })
        .unwrap_or_else(|| {
            float_share(count, ratio, (scale_numerator, scale_denominator), rounding)
        })
}

/// `ratio` as `numerator / 10^digits`, from its shortest decimal form, if that fits.
fn decimal_fraction(ratio: f32) -> Option<(u128, u128)> {
    // `Display` never uses exponent notation, so this is plain digits and a point.
    let text = ratio.to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let denominator = 10_u128.checked_pow(u32::try_from(fraction.len()).ok()?)?;
    let numerator = format!("{whole}{fraction}").parse().ok()?;
    Some((numerator, denominator))
}

/// The share in floating point, for ratios too small to spell out in a `u128`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Only tiny positive ratios get here, and the cast saturates."
)]
fn float_share(
    count: usize,
    ratio: f32,
    (scale_numerator, scale_denominator): (u128, u128),
    rounding: Rounding,
) -> usize {
    let product =
        count as f64 * f64::from(ratio) * scale_numerator as f64 / scale_denominator as f64;
    match rounding {
        Rounding::Nearest => product.round() as usize,
        Rounding::Up => product.ceil() as usize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_use_the_ratio_as_written() {
        assert_eq!(share_of(300, 0.09, Rounding::Up), 27);
        assert_eq!(share_of(450, 0.13, Rounding::Nearest), 59);
        assert_eq!(share_of(500, 0.1, Rounding::Nearest), 50);
        assert_eq!(share_of(40_000, 0.05, Rounding::Up), 2_000);
    }

    #[test]
    fn shares_round_halves_up_and_partial_counts_up() {
        assert_eq!(share_of(10, 0.25, Rounding::Nearest), 3);
        assert_eq!(share_of(10, 0.24, Rounding::Nearest), 2);
        assert_eq!(share_of(11, 0.1, Rounding::Up), 2);
        assert_eq!(share_of(10, 1.0, Rounding::Nearest), 10);
        // 40 % of 10 % of 125 is exactly 5; 0.1 × 0.4 in f32 is 0.040000003.
        assert_eq!(scaled_share_of(125, 0.1, (2, 5), Rounding::Up), 5);
    }

    #[test]
    fn empty_or_invalid_shares_are_zero_and_tiny_ratios_still_count() {
        assert_eq!(share_of(0, 0.5, Rounding::Up), 0);
        assert_eq!(share_of(10, 0.0, Rounding::Up), 0);
        assert_eq!(share_of(10, f32::NAN, Rounding::Up), 0);
        assert_eq!(share_of(10, 1e-30, Rounding::Up), 1);
        assert_eq!(share_of(10, 1e-30, Rounding::Nearest), 0);
    }
}
