use serde::{Deserialize, Serialize};

/// A place for a panel. Numbers tell panels of the same kind apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Places,
    Local,
    Transfers,
    /// Where files open while none is open.
    Editor,
    Files(u32),
    Terminal(u32),
    Document(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub size: f32,
    pub content: Arrangement,
}

/// How the panels are split and tabbed. Sizes count only in relation to each other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arrangement {
    Split { direction: Direction, parts: Vec<Part> },
    Tabs { slots: Vec<Slot>, active: usize },
}

impl Side {
    fn direction(self) -> Direction {
        match self {
            Self::Left | Self::Right => Direction::Row,
            Self::Bottom => Direction::Column,
        }
    }
}

impl Arrangement {
    pub fn tabs(slots: impl IntoIterator<Item = Slot>) -> Self {
        Self::Tabs {
            slots: slots.into_iter().collect(),
            active: 0,
        }
    }

    pub fn row(parts: impl IntoIterator<Item = (f32, Self)>) -> Self {
        Self::split(Direction::Row, parts)
    }

    pub fn column(parts: impl IntoIterator<Item = (f32, Self)>) -> Self {
        Self::split(Direction::Column, parts)
    }

    fn split(direction: Direction, parts: impl IntoIterator<Item = (f32, Self)>) -> Self {
        let parts = parts.into_iter().map(|(size, content)| Part { size, content });
        Self::Split {
            direction,
            parts: parts.collect(),
        }
    }

    pub fn groups(&self) -> Vec<(&[Slot], usize)> {
        match self {
            Self::Tabs { slots, active } => vec![(slots, *active)],
            Self::Split { parts, .. } => parts.iter().flat_map(|part| part.content.groups()).collect(),
        }
    }

    pub fn slots(&self) -> impl Iterator<Item = Slot> {
        self.groups().into_iter().flat_map(|(slots, _)| slots.iter().copied())
    }

    pub fn contains(&self, slot: Slot) -> bool {
        self.slots().any(|other| other == slot)
    }

    /// The panels in front of their groups.
    pub fn shown(&self) -> impl Iterator<Item = Slot> {
        let groups = self.groups().into_iter();
        groups.filter_map(|(slots, active)| slots.get(active).copied())
    }

    /// Leaves out panels, and the groups and splits that would be empty.
    pub fn keep(self, keeps: &impl Fn(Slot) -> bool) -> Option<Self> {
        match self {
            Self::Tabs { slots, active } => {
                let kept_before = slots.iter().take(active).filter(|slot| keeps(**slot)).count();
                let slots: Vec<_> = slots.into_iter().filter(|slot| keeps(*slot)).collect();
                let active = kept_before.min(slots.len().checked_sub(1)?);
                Some(Self::Tabs { slots, active })
            }
            Self::Split { direction, parts } => {
                let parts = parts.into_iter().filter_map(|part| {
                    let content = part.content.keep(keeps)?;
                    Some(Part { content, ..part })
                });
                join(direction, parts.collect())
            }
        }
    }

    pub fn without(self, slot: Slot) -> Option<Self> {
        self.keep(&|other| other != slot)
    }

    /// Puts other panels where one is now, with the given one of them in front if it was.
    pub fn replace(self, old: Slot, new: &[Slot], front: usize) -> Self {
        self.map_groups(&|slots, active| {
            let Some(index) = slots.iter().position(|slot| *slot == old) else {
                return active;
            };
            slots.splice(index..=index, new.iter().copied());
            match active {
                active if active < index => active,
                active if active == index => index + front.min(new.len().saturating_sub(1)),
                active => (active + new.len()).saturating_sub(1),
            }
        })
    }

    /// Adds a tab behind a panel's own tab and shows it.
    pub fn with_tab_after(self, neighbor: Slot, slot: Slot) -> Self {
        self.map_groups(
            &|slots, active| match slots.iter().position(|other| *other == neighbor) {
                Some(index) => {
                    slots.insert(index + 1, slot);
                    index + 1
                }
                None => active,
            },
        )
    }

    fn map_groups(self, change: &impl Fn(&mut Vec<Slot>, usize) -> usize) -> Self {
        match self {
            Self::Tabs { mut slots, active } => {
                let active = change(&mut slots, active);
                Self::Tabs { slots, active }
            }
            Self::Split { direction, parts } => {
                let parts = parts.into_iter().map(|part| Part {
                    content: part.content.map_groups(change),
                    ..part
                });
                Self::Split {
                    direction,
                    parts: parts.collect(),
                }
            }
        }
    }

    /// Splits the group of a panel. The new group gets the given share of it.
    pub fn with_split_beside(self, neighbor: Slot, side: Side, share: f32, slot: Slot) -> Self {
        match self {
            Self::Tabs { ref slots, .. } if slots.contains(&neighbor) => self.with_edge(side, share, slot),
            Self::Tabs { .. } => self,
            Self::Split { direction, parts } => {
                let parts = parts.into_iter().map(|part| Part {
                    content: part.content.with_split_beside(neighbor, side, share, slot),
                    ..part
                });
                Self::Split {
                    direction,
                    parts: flatten(direction, parts.collect()),
                }
            }
        }
    }

    /// Puts a new group at an edge of everything.
    pub fn with_edge(self, side: Side, share: f32, slot: Slot) -> Self {
        let direction = side.direction();
        let rest = Part {
            size: 1. - share,
            content: self,
        };
        let added = Part {
            size: share,
            content: Self::tabs([slot]),
        };
        let parts = match side {
            Side::Left => vec![added, rest],
            Side::Right | Side::Bottom => vec![rest, added],
        };
        Self::Split {
            direction,
            parts: flatten(direction, parts),
        }
    }

    /// Whether both have the same panels in the same places, whatever their sizes.
    pub fn has_same_shape(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Tabs { slots, .. }, Self::Tabs { slots: others, .. }) => slots == others,
            (
                Self::Split { direction, parts },
                Self::Split {
                    direction: other_direction,
                    parts: others,
                },
            ) => {
                let mut pairs = parts.iter().zip(others);
                direction == other_direction
                    && parts.len() == others.len()
                    && pairs.all(|(part, other)| part.content.has_same_shape(&other.content))
            }
            _ => false,
        }
    }
}

fn join(direction: Direction, parts: Vec<Part>) -> Option<Arrangement> {
    let mut parts = flatten(direction, parts);
    if parts.len() > 1 {
        return Some(Arrangement::Split { direction, parts });
    }
    parts.pop().map(|part| part.content)
}

/// Joins a split with splits inside it that run in the same direction.
fn flatten(direction: Direction, parts: Vec<Part>) -> Vec<Part> {
    let mut flat = Vec::with_capacity(parts.len());
    for Part { size, content } in parts {
        match content {
            Arrangement::Split {
                direction: inner,
                parts,
            } if inner == direction => {
                let total: f32 = parts.iter().map(|part| part.size).sum();
                flat.extend(parts.into_iter().map(|part| Part {
                    size: size * part.size / total,
                    ..part
                }));
            }
            content => flat.push(Part { size, content }),
        }
    }
    flat
}

#[cfg(test)]
#[path = "../../../tests/screens/workspace/arrangement.rs"]
mod tests;
