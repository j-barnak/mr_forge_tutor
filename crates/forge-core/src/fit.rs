//! Fitting the schedule to the learner, and checking how well it predicts.
//!
//! The schedule (FSRS) predicts the chance of recalling a topic. Its standard
//! parameters describe an average learner; with enough history of one's own
//! they can be trained to fit better. That is only worth adopting if the new
//! parameters predict reviews they were *not* trained on better than the old
//! ones do, so the latest fifth of the history is held back for that test.
//!
//! Nothing here is stored. The parameters live in the settings, which sync.

use chrono::{DateTime, Utc};
use fsrs::{compute_parameters, ComputeParametersInput, ComputeParametersVersion, FSRSItem, FSRSReview, FSRS};

use crate::state::State;

/// Reviews with a day or more since the one before: fewer than this and a fit means little.
pub const ENOUGH: usize = 300;
/// How much lower the log loss on held-back reviews must be for new parameters to be taken.
const MARGIN: f32 = 0.005;

/// How well a set of parameters predicted a set of reviews. Lower is better for both.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    pub log_loss: f32,
    /// Average gap between predicted and actual recall, over groups of similar reviews.
    pub rmse: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fit {
    /// Not enough history yet.
    TooFew { have: usize, need: usize },
    /// Trained, and the result predicted held-back reviews no better: the current parameters stay.
    Kept { reviews: usize, current: Quality, trained: Quality },
    /// Trained, and the result predicted held-back reviews better: these are the parameters to use.
    Better { reviews: usize, current: Quality, trained: Quality, parameters: Vec<f32> },
    Failed(String),
}

/// One review that can be predicted: everything before it on the same topic, then itself.
#[derive(Clone, Debug)]
pub struct Sample {
    pub at: DateTime<Utc>,
    pub item: FSRSItem,
}

/// Every review with at least a day since the one before it on the same topic, oldest first.
pub fn samples(state: &State) -> Vec<Sample> {
    let mut out = Vec::new();
    for card in state.cards.values() {
        let mut history: Vec<_> = card.history.iter().collect();
        history.sort_by_key(|p| p.at);
        let mut reviews: Vec<FSRSReview> = Vec::new();
        for (i, past) in history.iter().enumerate() {
            // Whole days, as the schedule counts them.
            let days = if i == 0 { 0 } else { (past.at.date_naive() - history[i - 1].at.date_naive()).num_days().max(0) };
            reviews.push(FSRSReview { rating: past.grade.rating(), delta_t: days as f32 });
            if i > 0 && days >= 1 {
                out.push(Sample { at: past.at, item: FSRSItem { reviews: reviews.clone() } });
            }
        }
    }
    out.sort_by_key(|s| s.at);
    out
}

fn quality(parameters: &[f32], items: Vec<FSRSItem>) -> Result<Quality, String> {
    let model = FSRS::new(parameters).map_err(|e| e.to_string())?;
    let e = model.evaluate(items, |_| true).map_err(|e| e.to_string())?;
    Ok(Quality { log_loss: e.log_loss, rmse: e.rmse_bins })
}

fn train(items: Vec<FSRSItem>) -> Result<Vec<f32>, String> {
    compute_parameters(ComputeParametersInput { train_set: items, model_version: ComputeParametersVersion::Fsrs6, ..Default::default() }).map_err(|e| e.to_string())
}

/// Train on the learner's history and say whether the result is worth taking.
pub fn fit(state: &State, current: &[f32]) -> Fit {
    fit_samples(samples(state), current, ENOUGH)
}

pub fn fit_samples(all: Vec<Sample>, current: &[f32], need: usize) -> Fit {
    if all.len() < need {
        return Fit::TooFew { have: all.len(), need };
    }
    let items: Vec<FSRSItem> = all.into_iter().map(|s| s.item).collect();
    let reviews = items.len();
    // The latest fifth is held back: both sets of parameters are judged on reviews neither was trained on.
    let cut = reviews * 4 / 5;
    let (early, late) = (items[..cut].to_vec(), items[cut..].to_vec());
    let run = || -> Result<Fit, String> {
        let trial = train(early)?;
        let (was, now) = (quality(current, late.clone())?, quality(&trial, late)?);
        if !(now.log_loss.is_finite() && now.log_loss < was.log_loss - MARGIN) {
            return Ok(Fit::Kept { reviews, current: was, trained: now });
        }
        // Worth taking: train once more on everything, so the latest reviews count too.
        let parameters = train(items.clone())?;
        FSRS::new(&parameters).map_err(|e| e.to_string())?;
        Ok(Fit::Better { reviews, current: was, trained: now, parameters })
    };
    run().unwrap_or_else(Fit::Failed)
}

/// Predicted recall against what happened, for reviews the schedule expected about equally.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    /// Lower and upper edge of the predicted recall in this band.
    pub from: f32,
    pub to: f32,
    pub reviews: usize,
    pub predicted: f32,
    pub recalled: f32,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Calibration {
    pub reviews: usize,
    pub predicted: f32,
    pub recalled: f32,
    pub bands: Vec<Band>,
}

const EDGES: [f32; 7] = [0.0, 0.5, 0.7, 0.8, 0.9, 0.95, 1.0001];

/// For every past review that could be predicted: what the schedule expected just before it, and what happened.
pub fn calibration(state: &State, parameters: &[f32]) -> Calibration {
    calibration_of(&samples(state), parameters)
}

pub fn calibration_of(all: &[Sample], parameters: &[f32]) -> Calibration {
    let Ok(model) = FSRS::new(parameters) else {
        return Calibration::default();
    };
    let mut sums = vec![(0usize, 0f32, 0f32); EDGES.len() - 1];
    for s in all {
        let Some((last, before)) = s.item.reviews.split_last() else { continue };
        let Ok(memory) = model.memory_state(FSRSItem { reviews: before.to_vec() }, None) else { continue };
        let p = model.current_retrievability(memory, last.delta_t);
        if !p.is_finite() {
            continue;
        }
        let band = EDGES.windows(2).position(|w| p >= w[0] && p < w[1]).unwrap_or(EDGES.len() - 2);
        sums[band].0 += 1;
        sums[band].1 += p;
        sums[band].2 += if last.rating > 1 { 1.0 } else { 0.0 };
    }
    let reviews: usize = sums.iter().map(|s| s.0).sum();
    if reviews == 0 {
        return Calibration::default();
    }
    Calibration {
        reviews,
        predicted: sums.iter().map(|s| s.1).sum::<f32>() / reviews as f32,
        recalled: sums.iter().map(|s| s.2).sum::<f32>() / reviews as f32,
        bands: sums.iter().enumerate().filter(|(_, s)| s.0 > 0).map(|(i, s)| Band { from: EDGES[i], to: EDGES[i + 1].min(1.0), reviews: s.0, predicted: s.1 / s.0 as f32, recalled: s.2 / s.0 as f32 }).collect(),
    }
}

/// The result in plain words.
pub fn words(fit: &Fit) -> String {
    let pct = |q: &Quality| format!("off by {:.1} points on average", q.rmse * 100.0);
    match fit {
        Fit::TooFew { have, need } => format!("Not enough history to fit the schedule to you yet: {have} reviews that came a day or more after the one before, and it takes {need}. Until then the standard schedule is used."),
        Fit::Kept { reviews, current, trained } => format!("Trained on {reviews} reviews. On the latest fifth, held back as a test, the schedule you have was {} and the trained one {}: no better, so nothing was changed.", pct(current), pct(trained)),
        Fit::Better { reviews, current, trained, .. } => format!("Trained on {reviews} reviews. On the latest fifth, held back as a test, the schedule you had was {} and the one fitted to you is {}.", pct(current), pct(trained)),
        Fit::Failed(why) => format!("The schedule could not be fitted, and nothing was changed: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;
    use fsrs::FSRS6_DEFAULT_PARAMETERS;

    /// A tiny fixed random source, so a run repeats exactly.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 40) as f32 / (1u64 << 24) as f32
        }
    }

    /// Histories of a learner whose memory really follows `truth`.
    fn learner(truth: &[f32], cards: usize, seed: u64) -> Vec<Sample> {
        let model = FSRS::new(truth).unwrap();
        let mut rng = Rng(seed);
        let start = "2025-01-01T09:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let mut out = Vec::new();
        for c in 0..cards {
            let mut at = start + Duration::days((c % 40) as i64);
            let mut reviews = vec![FSRSReview { rating: if rng.next() < 0.7 { 3 } else { 1 }, delta_t: 0.0 }];
            for step in 0..8 {
                let memory = model.memory_state(FSRSItem { reviews: reviews.clone() }, None).unwrap();
                // Reviewed on a calendar of its own, sometimes early and sometimes late, as real study is.
                let gap = (([1.0, 2.0, 4.0, 7.0, 12.0, 20.0, 30.0, 45.0][step] * (0.5 + rng.next())).round() as i64).max(1);
                let p = model.current_retrievability(memory, gap as f32);
                at += Duration::days(gap);
                let rating = if rng.next() < p { if rng.next() < 0.15 { 2 } else { 3 } } else { 1 };
                reviews.push(FSRSReview { rating, delta_t: gap as f32 });
                out.push(Sample { at, item: FSRSItem { reviews: reviews.clone() } });
            }
        }
        out.sort_by_key(|s| s.at);
        out
    }

    /// A learner who forgets much faster than the average the standard parameters describe.
    fn forgetful() -> Vec<f32> {
        let mut p = FSRS6_DEFAULT_PARAMETERS.to_vec();
        for w in &mut p[..4] {
            *w *= 0.25;
        }
        // And whose memories strengthen far less with each recall.
        p[8] -= 1.3;
        p
    }

    #[test]
    fn too_little_history_changes_nothing() {
        let few = learner(&FSRS6_DEFAULT_PARAMETERS, 5, 3);
        assert!(matches!(fit_samples(few.clone(), &FSRS6_DEFAULT_PARAMETERS, ENOUGH), Fit::TooFew { have, need } if have == few.len() && need == ENOUGH));
    }

    #[test]
    fn a_learner_unlike_the_average_gets_a_schedule_that_predicts_them_better() {
        let history = learner(&forgetful(), 220, 7);
        let fitted = fit_samples(history.clone(), &FSRS6_DEFAULT_PARAMETERS, ENOUGH);
        let Fit::Better { current, trained, parameters, reviews } = &fitted else { panic!("{fitted:?}") };
        assert_eq!(*reviews, history.len());
        assert!(trained.log_loss < current.log_loss - MARGIN, "{current:?} {trained:?}");
        assert_eq!(parameters.len(), FSRS6_DEFAULT_PARAMETERS.len(), "the same kind of parameters the app already uses");
        // Judged on a second learner of the same kind, whose reviews it never saw.
        let other: Vec<FSRSItem> = learner(&forgetful(), 120, 99).into_iter().map(|s| s.item).collect();
        let (standard, own) = (quality(&FSRS6_DEFAULT_PARAMETERS, other.clone()).unwrap(), quality(parameters, other).unwrap());
        assert!(own.log_loss < standard.log_loss && own.rmse < standard.rmse, "{standard:?} {own:?}");
        // And the plain-words numbers agree: predicted recall is closer to what happened.
        let (before, after) = (calibration_of(&history, &FSRS6_DEFAULT_PARAMETERS), calibration_of(&history, parameters));
        assert!((after.predicted - after.recalled).abs() < (before.predicted - before.recalled).abs(), "{before:?} {after:?}");
        assert!(words(&fitted).contains("fitted to you"));
    }

    #[test]
    fn a_learner_the_standard_schedule_already_fits_keeps_it() {
        let history = learner(&FSRS6_DEFAULT_PARAMETERS, 220, 11);
        let fitted = fit_samples(history, &FSRS6_DEFAULT_PARAMETERS, ENOUGH);
        match &fitted {
            Fit::Kept { .. } => assert!(words(&fitted).contains("nothing was changed")),
            // Chance can favour the trained ones a little; they must then truly be better on the held-back reviews.
            Fit::Better { current, trained, .. } => assert!(trained.log_loss < current.log_loss - MARGIN),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn calibration_counts_every_review_once_and_stays_in_range() {
        let history = learner(&FSRS6_DEFAULT_PARAMETERS, 60, 5);
        let c = calibration_of(&history, &FSRS6_DEFAULT_PARAMETERS);
        assert_eq!(c.reviews, history.len());
        assert_eq!(c.bands.iter().map(|b| b.reviews).sum::<usize>(), history.len());
        for b in &c.bands {
            assert!(b.from <= b.predicted && b.predicted <= b.to + 0.001 && (0.0..=1.0).contains(&b.recalled), "{b:?}");
        }
        // The learner follows these very parameters, so prediction and outcome are close.
        assert!((c.predicted - c.recalled).abs() < 0.05, "{c:?}");
        assert_eq!(calibration_of(&[], &FSRS6_DEFAULT_PARAMETERS), Calibration::default());
    }
}
