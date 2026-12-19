//! Public entry points for lossless still-image WebP encoding.

use super::plans::*;
use super::*;

/// Encodes RGBA pixels to a raw lossless `VP8L` frame payload with libwebp-style options.
pub fn encode_lossless_rgba_to_vp8l_with_config(
    width: usize,
    height: usize,
    rgba: &[u8],
    config: &LosslessEncodingConfig,
) -> Result<Vec<u8>, EncoderError> {
    validate_rgba(width, height, rgba)?;
    validate_config(config)?;

    let argb = rgba_to_argb(rgba);
    let subtract_green = apply_subtract_green_transform(&argb);
    let mut best = None;

    for profile in lossless_candidate_profiles(config.z_level) {
        let mut profile_best =
            if let Some(candidate) = build_palette_candidate(width, height, &argb)? {
                Some(encode_palette_candidate_to_vp8l(
                    width, height, rgba, &candidate, &profile,
                )?)
            } else {
                None
            };

        let plans = collect_transform_plans(width, height, &argb, &subtract_green, &profile);
        let ranked_plans = shortlist_transform_plans(width, plans, &profile)?;
        for (estimate, plan) in ranked_plans {
            if profile_best
                .as_ref()
                .map(|encoded| should_stop_transform_search(encoded.len(), estimate, &profile))
                .unwrap_or(false)
            {
                break;
            }

            let encoded = encode_transform_plan_to_vp8l(width, height, rgba, &plan, &profile)?;
            if profile_best
                .as_ref()
                .map(|current| encoded.len() < current.len())
                .unwrap_or(true)
            {
                profile_best = Some(encoded);
            }
        }

        if let Some(encoded) = profile_best {
            if best
                .as_ref()
                .map(|current: &Vec<u8>| encoded.len() < current.len())
                .unwrap_or(true)
            {
                best = Some(encoded);
            }
        }
    }

    best.ok_or(EncoderError::Bitstream(
        "lossless encoder produced no candidate",
    ))
}
