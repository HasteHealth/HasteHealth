//! Applies a compiled policy to a resource in one walk over its elements.
//!
//! At each element the trie already holds the rule that matches it, so the
//! walk only reads it. What a rule leaves open is decided here:
//!
//! - an element no rule matches is entered when it has children, and
//!   otherwise gets the policy's default;
//! - `keep` on an element with children keeps what is under it, save for what
//!   a rule of its own says otherwise;
//! - an extension no rule names gets the policy's default wherever it is, even
//!   under a kept element: only the extensions inside a kept extension, which
//!   are part of it, are kept with it;
//! - an extension a rule keeps stays wherever it is, also on a primitive whose
//!   value goes by default, which is then left without a value;
//! - an element left without content is removed, and a required one is left
//!   holding the data-absent-reason `masked` instead.

use crate::{
    compile::{Act, CompiledPolicy, DefaultAction, Edge, Kind, NodeId, Rule, Shape, Slot, Source},
    policy::Generalize,
    transform::{holds, masked, reduce},
};
use chrono::NaiveDate;
use haste_fhir_model::r4::generated::{
    resources::Resource,
    types::{Extension, FHIRXhtml},
};
use haste_reflect::MetaValue;
use std::{any::Any, fmt};

/// One step of the way to an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Segment<'a> {
    Name(&'a str),
    Index(usize),
}

/// Where an element is in its resource. Displays as `Patient.name[0].family`.
#[derive(Clone, Copy, Debug)]
pub struct ElementPath<'a>(pub &'a [Segment<'a>]);

impl fmt::Display for ElementPath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .enumerate()
            .try_for_each(|(position, segment)| match segment {
                Segment::Name(name) if position == 0 => f.write_str(name),
                Segment::Name(name) => write!(f, ".{name}"),
                Segment::Index(index) => write!(f, "[{index}]"),
            })
    }
}

/// Told of every element a walk decides on: the element, the code of the
/// action taken on it and what chose that action. An element entered only to
/// reach its children is not reported; its children are.
pub trait Observer {
    /// `false` spares the walk from keeping track of where it is.
    const ACTIVE: bool = true;

    fn element(&mut self, path: ElementPath<'_>, action: &'static str, source: Source);
}

/// Observes nothing, at no cost.
impl Observer for () {
    const ACTIVE: bool = false;

    fn element(&mut self, _path: ElementPath<'_>, _action: &'static str, _source: Source) {}
}

/// What a walk decided for one element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub path: String,
    pub action: &'static str,
    pub source: Source,
}

/// Records every decision of a walk, in the order the elements are met.
#[derive(Clone, Debug, Default)]
pub struct Trace(pub Vec<Decision>);

impl Observer for Trace {
    fn element(&mut self, path: ElementPath<'_>, action: &'static str, source: Source) {
        self.0.push(Decision {
            path: path.to_string(),
            action,
            source,
        });
    }
}

/// The resource is of a type the policy was compiled without.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("resource type '{0}' has no definition to de-identify it by")]
pub struct UnknownResourceType(pub String);

/// What an element is under when no rule of its own matches it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Inherit {
    Nothing,
    /// An element that was kept.
    Keep,
    /// An extension that was kept, directly: its nested extensions are part
    /// of it.
    KeepExtension,
}

/// Whether anything of an element is left.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
    Content,
    Nothing,
}

fn left(content: bool) -> Left {
    if content {
        Left::Content
    } else {
        Left::Nothing
    }
}

const PRIMITIVE_FIELDS: [&str; 3] = ["id", "extension", "value"];

struct Walk<'p, 'o, O> {
    policy: &'p CompiledPolicy,
    today: NaiveDate,
    observer: &'o mut O,
    path: Vec<Segment<'p>>,
}

impl<'p, O: Observer> Walk<'p, '_, O> {
    fn note(&mut self, action: &'static str, source: Source) {
        if O::ACTIVE {
            self.observer
                .element(ElementPath(&self.path), action, source);
        }
    }

    fn enter(&mut self, segment: Segment<'p>) {
        if O::ACTIVE {
            self.path.push(segment);
        }
    }

    fn leave(&mut self) {
        if O::ACTIVE {
            self.path.pop();
        }
    }

    /// Walks the elements of `value`, answering whether any has content left.
    fn node(&mut self, id: NodeId, value: &mut dyn MetaValue, inherit: Inherit) -> bool {
        let policy = self.policy;
        policy.nodes[id].edges.iter().fold(false, |kept, edge| {
            let Some(holder) = value
                .get_field_mut(&edge.name)
                // An absent element has no type.
                .filter(|holder| !holder.fhir_type().is_empty())
            else {
                return kept;
            };
            // What is kept with an extension is its nested extensions. An
            // extension on its value is one like any other.
            let inherit = match inherit {
                Inherit::KeepExtension if !edge.extension => Inherit::Keep,
                inherit => inherit,
            };
            // Only an observed walk needs the name the element has here.
            if O::ACTIVE {
                self.path.push(Segment::Name(edge.label(holder)));
            }
            let content = self.edge(edge, holder, inherit);
            self.leave();
            kept | content
        })
    }

    /// Treats what `holder` holds for an element: its one value, or each of
    /// its values. What ends without content is removed.
    fn edge(&mut self, edge: &'p Edge, holder: &mut dyn MetaValue, inherit: Inherit) -> bool {
        // An extension's url stays as it is and is no content of its own: an
        // extension left with nothing else goes.
        if matches!(
            edge.shape,
            Shape::Single(Slot {
                kind: Kind::Fixed,
                ..
            })
        ) {
            return false;
        }
        if !holder.is_many() {
            let content = self.item(edge, holder, inherit) == Left::Content;
            if !content && (edge.required || !holder.clear()) {
                self.mask(edge, holder);
            }
            return content;
        }
        let (mut index, mut kept, mut marked) = (0, 0, false);
        holder.retain(&mut |item| {
            self.enter(Segment::Index(index));
            let content = self.item(edge, item, inherit) == Left::Content;
            self.leave();
            index += 1;
            kept += usize::from(content);
            // A required list that would be left empty holds one masked
            // value instead: the first, which is put aside until it is known
            // whether another value stays.
            let mark = !content && edge.required && kept == 0 && !marked;
            if mark {
                self.mask(edge, item);
                marked = true;
            }
            content || mark
        });
        if marked && kept > 0 {
            let mut first = true;
            holder.retain(&mut |_| !std::mem::take(&mut first));
        }
        if kept == 0 && !marked {
            holder.clear();
        }
        kept > 0
    }

    fn item(&mut self, edge: &'p Edge, item: &mut dyn MetaValue, inherit: Inherit) -> Left {
        let Some(slot) = edge.slot(item) else {
            // A value of a type the element is not defined to take: nothing
            // is known of what it holds.
            self.note("redact", Source::Default);
            return Left::Nothing;
        };
        if edge.extension {
            return self.extension(slot, item, inherit);
        }
        match slot.rule {
            Some(rule) => self.act(rule, slot.kind, item, false),
            None => self.unmatched(slot.kind, item, inherit),
        }
    }

    /// An element no rule matches: one with children is entered, and a value
    /// gets what it is under, or the policy's default.
    fn unmatched(&mut self, kind: Kind, item: &mut dyn MetaValue, inherit: Inherit) -> Left {
        match kind {
            Kind::Node(id) => left(self.node(id, item, inherit)),
            Kind::Resource => self.resource(item, inherit),
            Kind::Fixed => Left::Nothing,
            Kind::Primitive | Kind::System => {
                let (keep, source) = match inherit {
                    Inherit::Nothing => {
                        (self.policy.default == DefaultAction::Keep, Source::Default)
                    }
                    Inherit::Keep | Inherit::KeepExtension => (true, Source::Inherited),
                };
                self.note(if keep { "keep" } else { "redact" }, source);
                if keep {
                    self.kept(kind, item, inherit)
                } else {
                    self.dropped(kind, item)
                }
            }
        }
    }

    /// An extension is matched by the path rule of the element holding it,
    /// then by its url, then as the `Extension` type.
    fn extension(&mut self, slot: &Slot, item: &mut dyn MetaValue, inherit: Inherit) -> Left {
        let policy = self.policy;
        let by_url = || {
            let extension = item.as_any().downcast_ref::<Extension>()?;
            policy.extensions.get(&extension.url).map(|action| Rule {
                action: *action,
                source: Source::Extension,
            })
        };
        let rule = slot
            .rule
            .filter(|rule| rule.source == Source::Path)
            .or_else(by_url)
            .or(slot.rule);
        let Kind::Node(id) = slot.kind else {
            return Left::Nothing;
        };
        match (rule, inherit, policy.default) {
            (Some(rule), ..) => self.act(rule, slot.kind, item, true),
            (None, Inherit::KeepExtension, _) => {
                self.note("keep", Source::Inherited);
                left(self.node(id, item, Inherit::KeepExtension))
            }
            (None, _, DefaultAction::Keep) => {
                self.note("keep", Source::Default);
                left(self.node(id, item, Inherit::Nothing))
            }
            (None, _, DefaultAction::Redact) => {
                self.note("redact", Source::Default);
                Left::Nothing
            }
        }
    }

    fn act(&mut self, rule: Rule, kind: Kind, item: &mut dyn MetaValue, extension: bool) -> Left {
        let policy = self.policy;
        let act = &policy.actions[rule.action];
        self.note(act.code(), rule.source);
        match act {
            Act::Keep => match kind {
                Kind::Node(id) if extension => left(self.node(id, item, Inherit::KeepExtension)),
                Kind::Node(id) => left(self.node(id, item, Inherit::Keep)),
                Kind::Resource => self.resource(item, Inherit::Keep),
                Kind::Primitive | Kind::System | Kind::Fixed => {
                    self.kept(kind, item, Inherit::Keep)
                }
            },
            // The actions that take a key have no engine to run them yet.
            Act::Redact | Act::Keyed(_) => Left::Nothing,
            Act::Substitute(assign) => left(assign(item.as_any_mut())),
            Act::Generalize(generalize) => self.generalize(generalize, kind, item),
        }
    }

    /// The first case that holds decides. A case that cannot be decided drops
    /// the value: passing it on would be to guess.
    fn generalize(
        &mut self,
        generalize: &Generalize,
        kind: Kind,
        item: &mut dyn MetaValue,
    ) -> Left {
        let to = generalize
            .cases
            .iter()
            .find_map(|case| match holds(&case.when, &*item) {
                Some(true) => Some(Some(case.to)),
                Some(false) => None,
                None => Some(None),
            })
            .unwrap_or(generalize.otherwise);
        match to {
            Some(to) if reduce(item.as_any_mut(), to, generalize.age_over, self.today) => {
                self.kept(kind, item, Inherit::Nothing)
            }
            _ => Left::Nothing,
        }
    }

    /// What stays of a primitive whose value does: its extensions are treated
    /// as extensions are anywhere, and its id as a value no rule matches.
    fn kept(&mut self, kind: Kind, item: &mut dyn MetaValue, inherit: Inherit) -> Left {
        if !matches!(kind, Kind::Primitive) {
            return Left::Content;
        }
        let policy = self.policy;
        let extended = item.get_field("extension").is_some()
            && item.get_field_mut("extension").is_some_and(|extensions| {
                self.enter(Segment::Name(&policy.extension.name));
                let content = self.edge(&policy.extension, extensions, Inherit::Nothing);
                self.leave();
                content
            });
        if item.get_field("id").is_some() {
            let (keep, source) = match inherit {
                Inherit::Nothing => (policy.default == DefaultAction::Keep, Source::Default),
                Inherit::Keep | Inherit::KeepExtension => (true, Source::Inherited),
            };
            self.enter(Segment::Name("id"));
            self.note(if keep { "keep" } else { "redact" }, source);
            self.leave();
            if !keep && let Some(id) = item.get_field_mut("id") {
                id.clear();
            }
        }
        left(extended || item.get_field("value").is_some())
    }

    /// A value that goes by default. The extensions of a primitive are still
    /// matched as extensions are anywhere: one a rule keeps stays, on what is
    /// then a primitive without a value.
    fn dropped(&mut self, kind: Kind, item: &mut dyn MetaValue) -> Left {
        if !matches!(kind, Kind::Primitive) || item.get_field("extension").is_none() {
            return Left::Nothing;
        }
        // A code bound to a value set does not give up its value alone: with
        // a value it goes whole, as it does where a rule redacts it.
        if item.get_field("value").is_some() && item.get_field_mut("value").is_none() {
            return Left::Nothing;
        }
        let policy = self.policy;
        let extended = item.get_field_mut("extension").is_some_and(|extensions| {
            self.enter(Segment::Name(&policy.extension.name));
            let content = self.edge(&policy.extension, extensions, Inherit::Nothing);
            self.leave();
            content
        });
        if !extended {
            return Left::Nothing;
        }
        for field in ["id", "value"] {
            if let Some(field) = item.get_field_mut(field) {
                field.clear();
            }
        }
        if let Some(xhtml) = item.as_any_mut().downcast_mut::<FHIRXhtml>() {
            xhtml.value.clear();
        }
        Left::Content
    }

    /// A resource inside the resource: contained, or the entry of a bundle.
    fn resource(&mut self, item: &mut dyn MetaValue, inherit: Inherit) -> Left {
        match self.policy.roots.get(item.fhir_type()) {
            Some(root) => left(self.node(*root, item, inherit)),
            None => Left::Nothing,
        }
    }

    /// Leaves a redacted element that cannot be absent with nothing but the
    /// data-absent-reason `masked`. What it in turn cannot be without is left
    /// the same way, so that what remains is still an element of its type.
    fn mask(&self, edge: &Edge, item: &mut dyn MetaValue) {
        let kind = edge.slot(item).map_or(Kind::Primitive, |slot| slot.kind);
        self.blank(kind, item);
        if let Some(extensions) = extensions(item) {
            *extensions = Some(vec![masked()]);
        }
    }

    /// Empties `item`: whatever of it can be absent is, down to its values.
    /// An element of it that cannot be absent is masked, and of a list that
    /// cannot be empty one masked value stays.
    fn blank(&self, kind: Kind, item: &mut dyn MetaValue) {
        if item.clear() {
            return;
        }
        let node = match kind {
            Kind::Node(id) => Some(id),
            Kind::Resource => self.policy.roots.get(item.fhir_type()).copied(),
            Kind::Primitive => {
                for field in PRIMITIVE_FIELDS {
                    if let Some(field) = item.get_field_mut(field) {
                        field.clear();
                    }
                }
                // The one primitive whose value cannot be absent.
                if let Some(xhtml) = item.as_any_mut().downcast_mut::<FHIRXhtml>() {
                    xhtml.value.clear();
                }
                None
            }
            Kind::System => {
                if let Some(text) = item.as_any_mut().downcast_mut::<String>() {
                    text.clear();
                }
                None
            }
            Kind::Fixed => None,
        };
        for edge in node.iter().flat_map(|id| &self.policy.nodes[*id].edges) {
            let Some(child) = item.get_field_mut(&edge.name) else {
                continue;
            };
            if !edge.required {
                if !child.clear() {
                    let kind = edge.slot(child).map_or(Kind::Primitive, |slot| slot.kind);
                    self.blank(kind, child);
                }
            } else if child.is_many() {
                let mut first = true;
                child.retain(&mut |value| {
                    let stays = std::mem::take(&mut first);
                    if stays {
                        self.mask(edge, value);
                    }
                    stays
                });
            } else {
                self.mask(edge, child);
            }
        }
    }
}

/// The extensions of an element, as the list that holds them.
fn extensions(item: &mut dyn MetaValue) -> Option<&mut Option<Vec<Extension>>> {
    let held: &mut dyn Any = item.get_field_mut("extension")?;
    held.downcast_mut()
}

impl CompiledPolicy {
    /// De-identifies `resource` in place. `today` is the day ages are counted
    /// to, for the rules that depend on one.
    ///
    /// # Errors
    ///
    /// [`UnknownResourceType`] when the resource is of a type the policy was
    /// compiled without a definition for. The resource is then unchanged.
    pub fn apply(
        &self,
        resource: &mut Resource,
        today: NaiveDate,
    ) -> Result<(), UnknownResourceType> {
        self.observe(resource, today, &mut ())
    }

    /// [`apply`](Self::apply), telling `observer` of every element decided on.
    ///
    /// # Errors
    ///
    /// As [`apply`](Self::apply).
    pub fn observe<O: Observer>(
        &self,
        resource: &mut Resource,
        today: NaiveDate,
        observer: &mut O,
    ) -> Result<(), UnknownResourceType> {
        let type_name = resource.fhir_type();
        let root = *self
            .roots
            .get(type_name)
            .ok_or_else(|| UnknownResourceType(type_name.to_string()))?;
        let mut walk = Walk {
            policy: self,
            today,
            observer,
            path: Vec::new(),
        };
        walk.enter(Segment::Name(type_name));
        walk.node(root, resource, Inherit::Nothing);
        Ok(())
    }
}
