//! Checks finished WGSL with no GPU (plan: shaders, "How each shader is checked"; W5).
//!
//! naga is wgpu's own shader compiler. It parses and validates WGSL much as a browser does, and
//! natively it is what turns WGSL into Metal's shading language on a Mac or an iPhone. A test
//! that runs every shader through [`validate`] and [`to_metal`] catches a shader that won't
//! compile, on either platform, before any GPU sees it. naga is not the browser's compiler
//! (Chrome's is Tint), so the browser suite still checks the browser's side.
//!
//! [`struct_layout`] reads a struct's field offsets as WGSL lays them out, so a test can hold a
//! Rust `#[repr(C)]` block to its WGSL twin (W5); [`find_constant`] a fixed number's value, so a
//! test can hold a Rust constant to its WGSL twin ([`assert_same_constants!`]). [`fingerprint`] hashes finished text, so a test
//! can tell when a shader changed (the plan's fingerprints). [`inter_stage_variables`] counts what
//! a shader passes between its stages, so a renderer can ask a device for no more than it uses.

use naga::valid::{Capabilities, ModuleInfo, ValidationFlags, Validator};

/// A shader that parsed and validated, ready to translate or inspect.
#[derive(Debug)]
pub struct Checked {
    pub module: naga::Module,
    pub info: ModuleInfo,
}

/// Parses and validates `source`. The error names the shader and carries naga's message with
/// the line it points at.
pub fn validate(name: &str, source: &str) -> Result<Checked, String> {
    let module = naga::front::wgsl::parse_str(source)
        .map_err(|e| format!("{name}: {}", e.emit_to_string(source)))?;
    // WebGPU's own capabilities, as naga's default describes them.
    let info = Validator::new(ValidationFlags::all(), Capabilities::default())
        .validate(&module)
        .map_err(|e| format!("{name}: {}", e.emit_to_string(source)))?;
    Ok(Checked { module, info })
}

/// Translates a validated shader to Metal's shading language, as wgpu does on a Mac or an iPhone.
pub fn to_metal(name: &str, checked: &Checked) -> Result<String, String> {
    let options = naga::back::msl::Options {
        // Metal 2.4: iOS 15 and macOS 12, older than anything the app targets.
        lang_version: (2, 4),
        ..naga::back::msl::Options::default()
    };
    naga::back::msl::write_string(
        &checked.module,
        &checked.info,
        &options,
        &naga::back::msl::PipelineOptions::default(),
    )
    .map(|(text, _)| text)
    .map_err(|e| format!("{name}: can't translate to Metal: {e}"))
}

/// One member of a WGSL struct as WGSL lays it out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub offset: u32,
    pub size: u32,
}

/// The fields of struct `name` in a validated shader, with their offsets and sizes, and the
/// struct's whole size (padding included); `None` if there is no such struct.
pub fn struct_layout(checked: &Checked, name: &str) -> Option<(Vec<Field>, u32)> {
    let module = &checked.module;
    module.types.iter().find_map(|(_, ty)| {
        if ty.name.as_deref() != Some(name) {
            return None;
        }
        let naga::TypeInner::Struct { members, span } = &ty.inner else {
            return None;
        };
        let fields = members
            .iter()
            .map(|member| Field {
                name: member.name.clone().unwrap_or_default(),
                offset: member.offset,
                size: module.types[member.ty].inner.size(module.to_ctx()),
            })
            .collect();
        Some((fields, *span))
    })
}

/// The most inter-stage variables any render entry point in the shader needs: the smallest
/// `max_inter_stage_shader_variables` a device can have and still build a pipeline from it.
///
/// Counted as wgpu-core 30 counts them when it builds a pipeline (`validation.rs`, with the
/// deductions in `validation/shader_io_deductions.rs`), so a renderer can ask the device for
/// exactly what its shaders use instead of WebGPU's default of 16, which some GPUs don't offer:
///
/// - A vertex shader's user-defined outputs (`@location`), and its highest location plus one, as
///   locations can leave gaps. `clip_distances` takes a variable for every four slots from both.
/// - A fragment shader's user-defined inputs, and its highest location plus one. The built-ins
///   that travel between the stages take variables from the count: `front_facing`,
///   `sample_index`, `sample_mask`, `primitive_index`, `view_index`, `point_coord` and the
///   subgroup built-ins one each, barycentrics three, `position` none.
///
/// A point-list pipeline takes one more from the vertex side; that's the pipeline's topology, not
/// the shader's, so a caller drawing points adds it. Compute entry points count nothing.
pub fn inter_stage_variables(checked: &Checked) -> u32 {
    let module = &checked.module;
    module
        .entry_points
        .iter()
        .map(|entry| {
            let function = &entry.function;
            match entry.stage {
                naga::ShaderStage::Vertex => {
                    let outputs = function
                        .result
                        .as_ref()
                        .map(|result| bindings(module, result.ty, result.binding.as_ref()))
                        .unwrap_or_default();
                    let clip = outputs
                        .iter()
                        .map(|(binding, ty)| match binding {
                            naga::Binding::BuiltIn(naga::BuiltIn::ClipDistances) => {
                                match module.types[*ty].inner {
                                    naga::TypeInner::Array {
                                        size: naga::ArraySize::Constant(slots),
                                        ..
                                    } => slots.get().div_ceil(4),
                                    _ => 1,
                                }
                            }
                            _ => 0,
                        })
                        .sum::<u32>();
                    let (count, highest) = locations(&outputs);
                    (count + clip).max(highest.map_or(0, |l| l + 1 + clip))
                }
                naga::ShaderStage::Fragment => {
                    let inputs: Vec<_> = function
                        .arguments
                        .iter()
                        .flat_map(|argument| {
                            bindings(module, argument.ty, argument.binding.as_ref())
                        })
                        .collect();
                    let built_ins = inputs
                        .iter()
                        .map(|(binding, _)| match binding {
                            naga::Binding::BuiltIn(
                                naga::BuiltIn::FrontFacing
                                | naga::BuiltIn::SampleIndex
                                | naga::BuiltIn::SampleMask
                                | naga::BuiltIn::PrimitiveIndex
                                | naga::BuiltIn::SubgroupInvocationId
                                | naga::BuiltIn::SubgroupSize
                                | naga::BuiltIn::ViewIndex
                                | naga::BuiltIn::PointCoord,
                            ) => 1,
                            naga::Binding::BuiltIn(naga::BuiltIn::Barycentric { .. }) => 3,
                            _ => 0,
                        })
                        .sum::<u32>();
                    let (count, highest) = locations(&inputs);
                    // Unlike the vertex side, wgpu holds a fragment input's location to the limit
                    // itself, before the built-ins' deductions.
                    (count + built_ins).max(highest.map_or(0, |l| l + 1))
                }
                _ => 0,
            }
        })
        .max()
        .unwrap_or(0)
}

/// Every binding an entry point's argument or result carries, with its type: the binding itself,
/// or a struct's members' when the value is a struct of them.
fn bindings(
    module: &naga::Module,
    ty: naga::Handle<naga::Type>,
    binding: Option<&naga::Binding>,
) -> Vec<(naga::Binding, naga::Handle<naga::Type>)> {
    match (binding, &module.types[ty].inner) {
        (Some(binding), _) => vec![(binding.clone(), ty)],
        (None, naga::TypeInner::Struct { members, .. }) => members
            .iter()
            .filter_map(|member| Some((member.binding.clone()?, member.ty)))
            .collect(),
        (None, _) => Vec::new(),
    }
}

/// How many of `bindings` are user-defined (`@location`), and the highest location among them.
fn locations(bindings: &[(naga::Binding, naga::Handle<naga::Type>)]) -> (u32, Option<u32>) {
    let found: Vec<u32> = bindings
        .iter()
        .filter_map(|(binding, _)| match binding {
            naga::Binding::Location { location, .. } => Some(*location),
            naga::Binding::BuiltIn(_) => None,
        })
        .collect();
    (found.len() as u32, found.iter().copied().max())
}

/// A short, stable hash of shader text (64-bit FNV-1a, as hex), for fingerprint files.
pub fn fingerprint(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// The struct a shader declares under its own name `name`: as written, or as WESL's joining
/// writes an imported module's (`package_wgsl__1far_cards_CardModel` for `CardModel`), so a test
/// names a block as its file does and a move to another module doesn't break it (graphics library
/// plan, checkpoint 7). Returns the name found, its fields and its size; an error if there's none
/// or the name is ambiguous.
pub fn find_struct(checked: &Checked, name: &str) -> Result<(String, Vec<Field>, u32), String> {
    let joined = format!("_{name}");
    let mut found: Vec<&str> = checked
        .module
        .types
        .iter()
        .filter_map(|(_, ty)| ty.name.as_deref())
        .filter(|declared| {
            *declared == name || (declared.starts_with("package_") && declared.ends_with(&joined))
        })
        .collect();
    found.sort_unstable();
    found.dedup();
    match found.as_slice() {
        [only] => {
            let (fields, size) = struct_layout(checked, only).expect("a struct it just found");
            Ok(((*only).to_owned(), fields, size))
        }
        [] => Err(format!("no struct {name} in the shader")),
        many => Err(format!("{name} could be any of {many:?}")),
    }
}

/// Panics unless WGSL's struct `wgsl` (by its own name, [`find_struct`]) has exactly the fields
/// `fields` (Rust's, as `(name, offset)`, in order) and Rust's `size`: a uniform or storage
/// block written from Rust must match its twin byte for byte. [`assert_same_layout!`] reads a
/// Rust struct's fields for it.
pub fn assert_layout(checked: &Checked, wgsl: &str, fields: &[(&str, usize)], size: usize) {
    let (found, members, span) = find_struct(checked, wgsl).unwrap_or_else(|e| panic!("{e}"));
    let declared: Vec<(&str, usize)> = members
        .iter()
        .map(|f| (f.name.as_str(), f.offset as usize))
        .collect();
    if !fields.is_empty() {
        assert_eq!(
            declared, fields,
            "WGSL's {found} (left) and Rust's block (right) lay their fields out differently"
        );
    }
    assert_eq!(
        span as usize, size,
        "WGSL's {found} is {span} bytes and Rust's block {size}"
    );
}

/// Asserts a Rust block and its WGSL twin agree (graphics library plan, checkpoint 7): every named
/// field's offset, in order, and the whole size; or, with no fields listed, the size alone.
///
/// ```ignore
/// let suite = ShaderSuite::check(shaders::ALL);
/// assert_same_layout!(suite.get("scene"), "Frame", FrameBlock { view_proj, eye, light });
/// assert_same_layout!(suite.get("card"), "CardModel", CardModelGpu);
/// ```
#[macro_export]
macro_rules! assert_same_layout {
    ($checked:expr, $wgsl:expr, $rust:ty { $($field:ident),+ $(,)? }) => {
        $crate::check::assert_layout(
            $checked,
            $wgsl,
            &[$((stringify!($field), ::std::mem::offset_of!($rust, $field))),+],
            ::std::mem::size_of::<$rust>(),
        )
    };
    ($checked:expr, $wgsl:expr, $rust:ty) => {
        $crate::check::assert_layout($checked, $wgsl, &[], ::std::mem::size_of::<$rust>())
    };
}

/// A fixed number a shader declares with its type (`const GRAVITY: f32 = 9.81;`), as naga works
/// it out. One declared without a type (`const SPREAD = 3;`) is abstract, and naga works it into
/// where it's used and keeps none, so a twinned constant names its type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Constant {
    F32(f32),
    U32(u32),
    I32(i32),
    Bool(bool),
}

impl From<f32> for Constant {
    fn from(value: f32) -> Self {
        Self::F32(value)
    }
}

impl From<u32> for Constant {
    fn from(value: u32) -> Self {
        Self::U32(value)
    }
}

impl From<i32> for Constant {
    fn from(value: i32) -> Self {
        Self::I32(value)
    }
}

impl From<bool> for Constant {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

/// A count or a size kept as `usize` in Rust, twinned with a WGSL `u32`; one that doesn't fit is
/// a `u32::MAX`, which no shader's value matches.
impl From<usize> for Constant {
    fn from(value: usize) -> Self {
        Self::U32(u32::try_from(value).unwrap_or(u32::MAX))
    }
}

impl Constant {
    /// Whether Rust's value (`self`) is WGSL's `wgsl`: the same kind and the same value (a float
    /// to the bit).
    pub fn matches(self, wgsl: Constant) -> bool {
        use Constant::*;
        match (self, wgsl) {
            (F32(a), F32(b)) => a.to_bits() == b.to_bits(),
            (U32(a), U32(b)) => a == b,
            (I32(a), I32(b)) => a == b,
            (Bool(a), Bool(b)) => a == b,
            _ => false,
        }
    }
}

/// The value of global expression `handle`: a literal, or another constant's.
fn constant_value(
    module: &naga::Module,
    handle: naga::Handle<naga::Expression>,
) -> Result<Constant, String> {
    use naga::Literal as L;
    match &module.global_expressions[handle] {
        naga::Expression::Literal(literal) => match *literal {
            L::F32(v) => Ok(Constant::F32(v)),
            L::U32(v) => Ok(Constant::U32(v)),
            L::I32(v) => Ok(Constant::I32(v)),
            L::Bool(v) => Ok(Constant::Bool(v)),
            other => Err(format!("a {other:?}, which the checks don't read")),
        },
        naga::Expression::Constant(other) => constant_value(module, module.constants[*other].init),
        other => Err(format!("not a single number ({other:?})")),
    }
}

/// The fixed number a shader declares under its own name `name`: as written, or as WESL's joining
/// writes an imported module's (`package_numbers__1grid_CELLS` for `CELLS`), as [`find_struct`]
/// finds a struct. Returns the name found and its value; an error if there's none, the name is
/// ambiguous, or it isn't a single number.
pub fn find_constant(checked: &Checked, name: &str) -> Result<(String, Constant), String> {
    let joined = format!("_{name}");
    let mut found: Vec<(&str, naga::Handle<naga::Expression>)> = checked
        .module
        .constants
        .iter()
        .filter_map(|(_, constant)| Some((constant.name.as_deref()?, constant.init)))
        .filter(|(declared, _)| {
            *declared == name || (declared.starts_with("package_") && declared.ends_with(&joined))
        })
        .collect();
    found.sort_unstable_by_key(|(declared, _)| *declared);
    found.dedup_by_key(|(declared, _)| *declared);
    match found.as_slice() {
        [(only, init)] => {
            let value = constant_value(&checked.module, *init)
                .map_err(|why| format!("the shader's {only} is {why}"))?;
            Ok(((*only).to_owned(), value))
        }
        [] => Err(format!(
            "no constant {name} in the shader (one declared without a type, `const {name} = …;`, \
             naga works into its uses and keeps none: give it one)"
        )),
        many => Err(format!(
            "{name} could be any of {:?}",
            many.iter()
                .map(|(declared, _)| *declared)
                .collect::<Vec<_>>()
        )),
    }
}

/// Panics unless the shader declares a constant `name` ([`find_constant`]) whose value is Rust's
/// `rust` ([`Constant::matches`]). [`assert_same_constants!`] names the constants for it.
pub fn assert_constant(checked: &Checked, name: &str, rust: Constant) {
    let (found, wgsl) = find_constant(checked, name).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        rust.matches(wgsl),
        "WGSL's {found} is {wgsl:?} and Rust's {name} {rust:?}: a shader's fixed number and its \
         Rust twin have drifted apart"
    );
}

/// Asserts each Rust constant named has a WGSL twin of its own name, with its value (sandcastle-
/// sim's wish 9: its GPU step repeats the crate's fixed numbers, and a test held them by reading
/// the text). A path names its twin by its last part.
///
/// ```ignore
/// let suite = ShaderSuite::check(shaders::ALL);
/// assert_same_constants!(suite.get("step"), CELLS, GRAVITY, crate::step::SPREAD);
/// ```
#[macro_export]
macro_rules! assert_same_constants {
    ($checked:expr, $($rust:path),+ $(,)?) => {
        $(
            $crate::check::assert_constant(
                $checked,
                $crate::check::last_name(stringify!($rust)),
                $crate::check::Constant::from($rust),
            );
        )+
    };
}

/// The last part of a path as `stringify!` writes it (`crate :: step :: CELLS` is `CELLS`).
#[doc(hidden)]
pub fn last_name(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path).trim()
}

/// The iOS simulator's Metal passes 15 values between shader stages, where WebGPU's default is 16,
/// and a device can't be had from an adapter offering less than is asked.
pub const SIMULATOR_INTER_STAGE: u32 = 15;

/// A crate's shaders, checked together for its tests (graphics library plan, checkpoint 7): each
/// validated with naga and translated to Metal's language once, then asked what tests ask.
pub struct ShaderSuite {
    shaders: Vec<(String, String, Checked)>,
}

impl ShaderSuite {
    /// Validates every one of `shaders` (name, finished WGSL) and translates it to Metal's
    /// language, as a Mac or an iPhone would; panics naming every one that fails.
    pub fn check(shaders: &[(&str, &str)]) -> Self {
        assert!(!shaders.is_empty(), "no shaders to check");
        let mut checked = Vec::new();
        let mut failures = Vec::new();
        for (name, source) in shaders {
            match validate(name, source).and_then(|c| to_metal(name, &c).map(|_| c)) {
                Ok(c) => checked.push(((*name).to_owned(), (*source).to_owned(), c)),
                Err(e) => failures.push(e),
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        Self { shaders: checked }
    }

    /// The checked shader `name`; panics if the suite has none of that name.
    pub fn get(&self, name: &str) -> &Checked {
        self.shaders
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, _, c)| c)
            .unwrap_or_else(|| panic!("no shader {name} in the suite"))
    }

    /// The shaders' names, in the order given.
    pub fn names(&self) -> Vec<&str> {
        self.shaders.iter().map(|(n, _, _)| n.as_str()).collect()
    }

    /// The most inter-stage variables any shader passes ([`inter_stage_variables`]), and the four
    /// shaders passing the most, as `name count`.
    pub fn inter_stage(&self) -> (u32, Vec<String>) {
        let mut counts: Vec<(u32, &str)> = self
            .shaders
            .iter()
            .map(|(name, _, c)| (inter_stage_variables(c), name.as_str()))
            .collect();
        counts.sort_unstable_by(|a, b| b.cmp(a));
        let top = counts
            .iter()
            .take(4)
            .map(|(n, name)| format!("{name} {n}"))
            .collect();
        (counts[0].0, top)
    }

    /// Panics unless the device is asked (`asked`, the crate's constant `constant`) for exactly
    /// the inter-stage variables the shaders pass at most, and that's no more than the iOS
    /// simulator offers ([`SIMULATOR_INTER_STAGE`]).
    pub fn assert_inter_stage(&self, asked: u32, constant: &str) {
        let (most, top) = self.inter_stage();
        assert_eq!(
            most,
            asked,
            "the shaders pass at most {most} inter-stage variables ({}), but the device is asked \
             for {asked}: set {constant} to {most}",
            top.join(", "),
        );
        assert!(
            most <= SIMULATOR_INTER_STAGE,
            "{} pass more than the iOS simulator's {SIMULATOR_INTER_STAGE} inter-stage variables",
            top.join(", ")
        );
    }

    /// Every shader's fingerprint ([`fingerprint`]), one `name print` line each, sorted by name.
    pub fn fingerprints(&self) -> String {
        let mut prints: Vec<(&str, String)> = self
            .shaders
            .iter()
            .map(|(name, source, _)| (name.as_str(), fingerprint(source)))
            .collect();
        prints.sort_unstable();
        prints
            .iter()
            .map(|(name, print)| format!("{name} {print}\n"))
            .collect()
    }

    /// Panics unless every shader matches its fingerprint in `path`, so a change to any shader's
    /// final text, meant or not, is seen. With the environment variable `bless` set, writes the
    /// file instead: the command to re-record after a change you meant (`test` names it).
    pub fn assert_fingerprints(&self, path: &std::path::Path, bless: &str, test: &str) {
        let now = self.fingerprints();
        if std::env::var_os(bless).is_some() {
            std::fs::write(path, &now)
                .unwrap_or_else(|e| panic!("can't write {}: {e}", path.display()));
            return;
        }
        let recorded = std::fs::read_to_string(path).unwrap_or_default();
        assert_eq!(
            recorded, now,
            "a shader's final text changed. If you meant it, re-bless: {bless}=1 {test}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADER: &str = "struct Frame { view_proj: mat4x4f, light: vec4f, scale: f32 }\n\
        @group(0) @binding(0) var<uniform> frame: Frame;\n\
        @vertex fn vs(@location(0) p: vec3f) -> @builtin(position) vec4f {\n\
          return frame.view_proj * vec4f(p * frame.scale, 1.0);\n\
        }\n";

    #[test]
    fn validates_and_translates() {
        let checked = validate("test", SHADER).unwrap();
        assert!(to_metal("test", &checked).unwrap().contains("metal_stdlib"));
    }

    #[test]
    fn a_mistake_names_the_shader_and_the_line() {
        let error = validate("broken", &SHADER.replace("frame.scale", "frame.size")).unwrap_err();
        assert!(error.starts_with("broken:"), "{error}");
        assert!(error.contains("size"), "{error}");
    }

    #[test]
    fn reads_a_struct_as_wgsl_lays_it_out() {
        let checked = validate("test", SHADER).unwrap();
        let (fields, size) = struct_layout(&checked, "Frame").unwrap();
        let at: Vec<(&str, u32, u32)> = fields
            .iter()
            .map(|f| (f.name.as_str(), f.offset, f.size))
            .collect();
        assert_eq!(
            at,
            [("view_proj", 0, 64), ("light", 64, 16), ("scale", 80, 4)]
        );
        // A struct with a vec4 rounds up to 16 bytes.
        assert_eq!(size, 96);
        assert!(struct_layout(&checked, "Nope").is_none());
    }

    #[test]
    fn counts_inter_stage_variables_as_wgpu_does() {
        // A vertex shader with no outputs but its position needs none.
        assert_eq!(
            inter_stage_variables(&validate("plain", SHADER).unwrap()),
            0
        );

        // Three outputs, but at locations 0, 1 and 5: a device needs six for the gap.
        let gapped = "struct Out { @builtin(position) p: vec4f, @location(0) a: vec4f,\n\
              @location(1) b: vec2f, @location(5) c: f32 }\n\
            @vertex fn vs() -> Out { return Out(vec4f(0.0), vec4f(0.0), vec2f(0.0), 0.0); }\n";
        assert_eq!(
            inter_stage_variables(&validate("gapped", gapped).unwrap()),
            6
        );

        // A fragment shader's front_facing takes one: four inputs and it need five.
        let facing = "struct In { @location(0) a: vec4f, @location(1) b: vec4f,\n\
              @location(2) c: vec4f, @location(3) d: vec4f }\n\
            @fragment fn fs(input: In, @builtin(front_facing) front: bool) -> @location(0) vec4f {\n\
              return select(input.a + input.b, input.c + input.d, front);\n\
            }\n";
        assert_eq!(
            inter_stage_variables(&validate("facing", facing).unwrap()),
            5
        );

        // position, on the fragment side, takes nothing.
        let positioned = "@fragment fn fs(@builtin(position) p: vec4f, @location(0) a: vec4f)\n\
              -> @location(0) vec4f { return p + a; }\n";
        assert_eq!(
            inter_stage_variables(&validate("positioned", positioned).unwrap()),
            1
        );
    }

    #[test]
    fn fingerprints_are_stable_and_tell_text_apart() {
        assert_eq!(fingerprint("a"), fingerprint("a"));
        assert_ne!(fingerprint("a"), fingerprint("b"));
        assert_eq!(fingerprint("").len(), 16);
    }
}
