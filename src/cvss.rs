//! CVSS v3.1 base score, computed from the vector.
//!
//! OSV gives advisories a `severity` array whose entries are `{type, score}`;
//! for `CVSS_V3` the score is the vector (`CVSS:3.1/AV:N/...`), never the
//! numeric base score. To offer a numeric gate (`--min-cvss`) and a sortable
//! value in the report we compute the base score ourselves, following the
//! official specification (including the scope-changed impact formula and the
//! `Roundup` half-up rule at one decimal place).
//!
//! Only CVSS v3.0/v3.1 vectors are understood; v2 and v4 vectors return `None`
//! rather than guessing.

/// Base score of a CVSS v3.0/v3.1 vector, or `None` when the vector is not a
/// complete v3 vector.
pub fn score_from_vector(vector: &str) -> Option<f64> {
    let mut av = None;
    let mut ac = None;
    let mut pr = None;
    let mut ui = None;
    let mut scope_changed = None;
    let mut c = None;
    let mut i = None;
    let mut a = None;

    for part in vector.trim().split('/') {
        let Some((key, value)) = part.split_once(':') else {
            // The leading `CVSS:3.1` metric has a colon too, so a part without
            // one is malformed.
            return None;
        };
        match key {
            "CVSS" => {
                // Only v3 metrics are modelled here.
                if !matches!(value, "3.0" | "3.1") {
                    return None;
                }
            }
            "AV" => {
                av = Some(match value {
                    "N" => 0.85,
                    "A" => 0.62,
                    "L" => 0.55,
                    "P" => 0.2,
                    _ => return None,
                })
            }
            "AC" => {
                ac = Some(match value {
                    "L" => 0.77,
                    "H" => 0.44,
                    _ => return None,
                })
            }
            "PR" => pr = Some(value),
            "UI" => {
                ui = Some(match value {
                    "N" => 0.85,
                    "R" => 0.62,
                    _ => return None,
                })
            }
            "S" => {
                scope_changed = Some(match value {
                    "U" => false,
                    "C" => true,
                    _ => return None,
                })
            }
            "C" => c = Some(impact(value)?),
            "I" => i = Some(impact(value)?),
            "A" => a = Some(impact(value)?),
            _ => {}
        }
    }

    let pr = pr?;
    let changed = scope_changed?;
    // PR depends on whether the scope is changed.
    let pr_weight = match (pr, changed) {
        ("N", _) => 0.85,
        ("L", false) => 0.62,
        ("L", true) => 0.68,
        ("H", false) => 0.27,
        ("H", true) => 0.5,
        _ => return None,
    };

    let (c, i, a) = (c?, i?, a?);
    let isc_base = 1.0 - (1.0 - c) * (1.0 - i) * (1.0 - a);
    let impact = if changed {
        7.52 * (isc_base - 0.029) - 3.25 * (isc_base - 0.02).powi(15)
    } else {
        6.42 * isc_base
    };
    let exploitability = 8.22 * av? * ac? * pr_weight * ui?;

    if impact <= 0.0 {
        return Some(0.0);
    }
    let base = if changed {
        1.08 * (impact + exploitability)
    } else {
        impact + exploitability
    };
    Some(roundup(base.min(10.0)))
}

/// CVSS v3.1 `Roundup`: the smallest number, to one decimal place, that is
/// greater than or equal to the input.
fn roundup(input: f64) -> f64 {
    // Work in integer ten-thousandths to dodge floating-point drift, exactly
    // as the specification's reference implementation does.
    let scaled = (input * 100_000.0).round() as i64;
    if scaled % 10_000 == 0 {
        scaled as f64 / 100_000.0
    } else {
        ((scaled / 10_000) + 1) as f64 / 10.0
    }
}

/// Confidentiality/Integrity/Availability impact weight, or `None` for an
/// unknown metric value.
fn impact(value: &str) -> Option<f64> {
    Some(match value {
        "H" => 0.56,
        "L" => 0.22,
        "N" => 0.0,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn critical_network_vector_scores_9_8() {
        let v = "CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H";
        assert_eq!(score_from_vector(v), Some(9.8));
    }

    #[test]
    fn high_privileges_lower_the_score() {
        let v = "CVSS:3.1/AV:N/AC:L/PR:H/UI:N/S:U/C:H/I:H/A:H";
        assert_eq!(score_from_vector(v), Some(7.2));
    }

    #[test]
    fn scope_changed_uses_the_other_formula() {
        let v = "CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:C/C:L/I:L/A:N";
        assert_eq!(score_from_vector(v), Some(6.1));
    }

    #[test]
    fn zero_impact_scores_zero() {
        let v = "CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:N";
        assert_eq!(score_from_vector(v), Some(0.0));
    }

    #[test]
    fn v3_0_is_accepted() {
        let v = "CVSS:3.0/AV:L/AC:L/PR:L/UI:N/S:U/C:H/I:H/A:H";
        assert_eq!(score_from_vector(v), Some(7.8));
    }

    #[test]
    fn non_v3_and_malformed_vectors_are_none() {
        assert_eq!(score_from_vector("CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N"), None);
        assert_eq!(score_from_vector("AV:N/AC:L"), None);
        assert_eq!(score_from_vector("not a vector"), None);
        assert_eq!(score_from_vector(""), None);
    }
}
