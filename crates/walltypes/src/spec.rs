//! The project specification a plan is made from: its wall assemblies, the layers and materials each is made of, the fire
//! rating it carries, the spaces it serves, and the criteria it names for the walls it fits.
//!
//! A spec is read strictly: a key this crate does not know is an error, and so is an assembly that names no criterion,
//! two assemblies of one code, a layer of nothing, or layers that do not sum to the thickness their assembly declares.
//! A spec that cannot be read is refused rather than half used.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

/// The longest code, name, material or space name a spec may hold, in characters.
pub const MAX_TEXT: usize = 256;
/// The most assemblies a spec may hold.
pub const MAX_ASSEMBLIES: usize = 512;
/// The most layers one assembly may hold.
pub const MAX_LAYERS: usize = 24;
/// The most spaces one assembly may name.
pub const MAX_SPACES: usize = 32;
/// The thickest layer or wall a spec may name, mm.
pub const MAX_THICKNESS_MM: f64 = 10_000.0;
/// Two thicknesses nearer than this are the same, mm.
pub const EPS: f64 = 0.01;

/// What a layer of an assembly is for, as the model's own layer functions are: a wall's structure, what it is built on,
/// its insulation, its membranes and its finishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Function {
    /// The layer that carries the wall.
    Structure,
    /// What the structure is built on.
    Substrate,
    /// Insulation.
    Thermal,
    /// A membrane: vapour, waterproofing, air.
    Membrane,
    /// A finish, inside or out.
    Finish,
}

/// One layer of an assembly, from the exterior side in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// What the layer is for.
    pub function: Function,
    /// The material's name, as the project's library has it; empty, the spec names none.
    #[serde(default)]
    pub material: String,
    /// Its thickness, mm.
    pub thickness_mm: f64,
}

/// One wall assembly the spec names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assembly {
    /// The code the plan reports and the app renders. Not a sentence.
    pub code: String,
    /// Its name as the spec writes it, for the person reading the plan.
    #[serde(default)]
    pub name: String,
    /// Where the spec takes it from: a section, a table, a page, as the document writes them. The plan carries it so a
    /// person can check an assembly against the rule it came from.
    #[serde(default)]
    pub source: Option<String>,
    /// `Some(true)` an exterior wall's, `Some(false)` an interior one's, `None` either.
    #[serde(default)]
    pub exterior: Option<bool>,
    /// The fire rating it carries, as the spec writes it ("EI 60", "REI 120"): compared by its letters and digits, so
    /// `EI 60` and `EI60` are one rating.
    #[serde(default)]
    pub fire_rating: Option<String>,
    /// The spaces it serves, as the rooms around a wall name them; empty, any.
    #[serde(default)]
    pub spaces: Vec<String>,
    /// Its layers, from the exterior side in, and so what it is made of.
    pub layers: Vec<Layer>,
    /// The thickness the spec declares for it, mm. Given, it must be its layers' sum.
    #[serde(default)]
    pub thickness_mm: Option<f64>,
}

impl Assembly {
    /// Its layers' thickness, mm.
    pub fn thickness(&self) -> f64 {
        self.layers.iter().map(|l| l.thickness_mm).sum()
    }

    /// Whether the layer of `function` is one of its own.
    pub fn has(&self, function: Function) -> bool {
        self.layers.iter().any(|l| l.function == function)
    }
}

/// The project specification.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    /// Its wall assemblies, each with the layers it is made of.
    pub assemblies: Vec<Assembly>,
    /// The wall parameter that carries a fire rating, when the project keeps one: the plan matches the spec's rating
    /// against this parameter's value and asks when a wall has none. `None`, no wall has a rating to match.
    #[serde(default)]
    pub fire_rating_parameter: Option<String>,
    /// The least thickness the spec allows an exterior wall, mm: a thinner wall is a question, never a guess.
    #[serde(default)]
    pub min_exterior_thickness_mm: Option<f64>,
}

impl Spec {
    /// A spec read from JSON, refused when it does not hold together.
    pub fn read(json: &str) -> Result<Spec, Problem> {
        let spec: Spec = serde_json::from_str(json).map_err(|e| Problem::Unreadable(e.to_string()))?;
        spec.check()?;
        Ok(spec)
    }

    /// What is wrong with the spec, if anything.
    pub fn check(&self) -> Result<(), Problem> {
        if self.assemblies.is_empty() {
            return Err(Problem::NoAssemblies);
        }
        if self.assemblies.len() > MAX_ASSEMBLIES {
            return Err(Problem::TooManyAssemblies(self.assemblies.len()));
        }
        if let Some(p) = &self.fire_rating_parameter {
            text(p, "the fire rating parameter")?;
        }
        if let Some(m) = self.min_exterior_thickness_mm {
            thickness(m, "`min_exterior_thickness_mm`")?;
        }
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for a in &self.assemblies {
            if a.code.trim().is_empty() {
                return Err(Problem::EmptyCode);
            }
            text(&a.code, "an assembly's code")?;
            text(&a.name, "an assembly's name")?;
            if let Some(source) = &a.source {
                text(source, "an assembly's source")?;
            }
            if !seen.insert(a.code.as_str()) {
                return Err(Problem::DuplicateCode(a.code.clone()));
            }
            if a.layers.is_empty() {
                return Err(Problem::NoLayers(a.code.clone()));
            }
            if a.layers.len() > MAX_LAYERS {
                return Err(Problem::TooManyLayers(a.code.clone()));
            }
            if !a.has(Function::Structure) {
                return Err(Problem::NoStructure(a.code.clone()));
            }
            for l in &a.layers {
                thickness(l.thickness_mm, "a layer's thickness")?;
                if l.thickness_mm <= 0.0 {
                    return Err(Problem::ThinLayer(a.code.clone()));
                }
                text(&l.material, "a layer's material")?;
            }
            if a.spaces.len() > MAX_SPACES {
                return Err(Problem::TooManySpaces(a.code.clone()));
            }
            for s in &a.spaces {
                if s.trim().is_empty() {
                    return Err(Problem::EmptySpace(a.code.clone()));
                }
                text(s, "a space")?;
            }
            if let Some(declared) = a.thickness_mm {
                thickness(declared, "an assembly's thickness")?;
                let sum = a.thickness();
                if (sum - declared).abs() > EPS {
                    return Err(Problem::ThicknessMismatch { code: a.code.clone(), layers: sum, declared });
                }
            }
            match &a.fire_rating {
                Some(r) if norm(r).is_empty() => return Err(Problem::EmptyRating(a.code.clone())),
                Some(r) => text(r, "a fire rating")?,
                None => {}
            }
            if a.exterior.is_none() && a.fire_rating.is_none() && a.spaces.is_empty() {
                return Err(Problem::NoCriteria(a.code.clone()));
            }
        }
        Ok(())
    }
}

/// A spec this crate refuses, and why.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// The text is not a spec: a key it does not know, a missing one, a value of the wrong kind.
    Unreadable(String),
    /// The spec names no assembly.
    NoAssemblies,
    /// More assemblies than a spec may hold.
    TooManyAssemblies(usize),
    /// Two assemblies of one code.
    DuplicateCode(String),
    /// An assembly whose code is nothing but spaces.
    EmptyCode,
    /// A code, a name, a material or a space name past [`MAX_TEXT`].
    LongText(String),
    /// An assembly with no layer.
    NoLayers(String),
    /// An assembly with more layers than one may hold.
    TooManyLayers(String),
    /// An assembly with no structure layer: every wall has one.
    NoStructure(String),
    /// An assembly naming more spaces than one may.
    TooManySpaces(String),
    /// A thickness that is not a finite number in range.
    NotFinite(String),
    /// A layer of nothing or less.
    ThinLayer(String),
    /// An assembly whose layers do not sum to the thickness it declares.
    ThicknessMismatch {
        /// Its code.
        code: String,
        /// Its layers' sum, mm.
        layers: f64,
        /// The thickness it declares, mm.
        declared: f64,
    },
    /// A fire rating with no letters or digits in it.
    EmptyRating(String),
    /// An assembly naming no criterion: it would fit every wall, and hide the ones that fit none.
    NoCriteria(String),
    /// A space name with nothing in it.
    EmptySpace(String),
}

impl Problem {
    /// The code the app renders.
    pub fn code(&self) -> &'static str {
        match self {
            Problem::Unreadable(_) => "unreadable",
            Problem::NoAssemblies => "no_assemblies",
            Problem::TooManyAssemblies(_) => "too_many_assemblies",
            Problem::DuplicateCode(_) => "duplicate_code",
            Problem::EmptyCode => "empty_code",
            Problem::LongText(_) => "long_text",
            Problem::NoLayers(_) => "no_layers",
            Problem::TooManyLayers(_) => "too_many_layers",
            Problem::NoStructure(_) => "no_structure",
            Problem::TooManySpaces(_) => "too_many_spaces",
            Problem::NotFinite(_) => "not_finite",
            Problem::ThinLayer(_) => "thin_layer",
            Problem::ThicknessMismatch { .. } => "thickness_mismatch",
            Problem::EmptyRating(_) => "empty_rating",
            Problem::NoCriteria(_) => "no_criteria",
            Problem::EmptySpace(_) => "empty_space",
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Unreadable(e) => write!(f, "the spec is not one: {e}"),
            Problem::NoAssemblies => write!(f, "the spec names no assembly"),
            Problem::TooManyAssemblies(n) => write!(f, "{n} assemblies; a spec holds up to {MAX_ASSEMBLIES}"),
            Problem::DuplicateCode(c) => write!(f, "two assemblies have the code `{c}`"),
            Problem::EmptyCode => write!(f, "an assembly has no code"),
            Problem::LongText(s) => write!(f, "`{s}` is longer than {MAX_TEXT} characters"),
            Problem::NoLayers(c) => write!(f, "assembly `{c}` has no layers, so nothing says what it is made of"),
            Problem::TooManyLayers(c) => write!(f, "assembly `{c}` has more than {MAX_LAYERS} layers"),
            Problem::NoStructure(c) => write!(f, "assembly `{c}` has no structure layer"),
            Problem::TooManySpaces(c) => write!(f, "assembly `{c}` names more than {MAX_SPACES} spaces"),
            Problem::NotFinite(k) => write!(f, "{k} is not a number from 0 to {MAX_THICKNESS_MM}"),
            Problem::ThinLayer(c) => write!(f, "assembly `{c}` has a layer of nothing or less"),
            Problem::ThicknessMismatch { code, layers, declared } => {
                write!(f, "assembly `{code}` declares {declared} mm and its layers make {layers} mm")
            }
            Problem::EmptyRating(c) => write!(f, "assembly `{c}`'s fire rating has no letters or digits"),
            Problem::NoCriteria(c) => {
                write!(f, "assembly `{c}` names no criterion: an exterior, a fire rating or a space")
            }
            Problem::EmptySpace(c) => write!(f, "assembly `{c}` names a space with nothing in it"),
        }
    }
}

impl std::error::Error for Problem {}

/// A rating or a space name compared by its letters and digits: `EI 60` is `EI60`, and a name's case does not matter.
pub(crate) fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_uppercase()).collect()
}

fn text(s: &str, what: &str) -> Result<(), Problem> {
    if s.chars().count() > MAX_TEXT {
        return Err(Problem::LongText(format!("{what}: {s}")));
    }
    Ok(())
}

fn thickness(v: f64, what: &str) -> Result<(), Problem> {
    if !v.is_finite() || !(0.0..=MAX_THICKNESS_MM).contains(&v) {
        return Err(Problem::NotFinite(what.to_string()));
    }
    Ok(())
}
