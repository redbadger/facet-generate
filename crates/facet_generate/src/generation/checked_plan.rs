//! The order of the checks that come before the generated code is written. It is
//! the same for each language.
//!
//! 1. Every check that does not need the items of the plugins, for every module
//!    ([`Plan::check`]).
//! 2. The items of every module ([`Plan::collect_items`]).
//! 3. Every check that reads the items, for every module
//!    ([`Plan::check_items`]).
//!
//! So a plugin gets only a registry that the generator can use, and an error
//! from a plugin does not hide an error of the registry.

use std::{io, ops::Deref, sync::Arc};

use super::plugin_items::PluginItem;

/// What the generator of one language needs to check and write one module. It
/// does not hold the items of the plugins, because they come after the checks
/// of the registry. [`CheckedPlan`] holds them.
///
/// Only [`CheckedPlan::of_modules`] calls these functions.
pub(crate) trait Plan {
    /// Runs every check of the module that does not need the items.
    ///
    /// # Errors
    ///
    /// Returns an [`InvalidInput`](io::ErrorKind::InvalidInput) error that names
    /// the first fault.
    fn check(&self) -> io::Result<()>;

    /// Asks the plugins for their items. This function is the only source of the
    /// items of a module. It can read all of the plan, because
    /// [`check`](Self::check) accepted it.
    ///
    /// # Errors
    ///
    /// Returns an error if a plugin cannot make its items.
    fn collect_items(&self) -> io::Result<Vec<PluginItem>>;

    /// Runs every check of the module that reads the items.
    ///
    /// # Errors
    ///
    /// Returns an [`InvalidInput`](io::ErrorKind::InvalidInput) error that names
    /// the first fault.
    fn check_items(&self, items: &[PluginItem]) -> io::Result<()>;
}

/// A plan that passed the checks of its generator, with the items of its
/// module. The generator can write only such a plan.
pub(crate) struct CheckedPlan<P> {
    plan: P,
    items: Arc<[PluginItem]>,
}

impl<P: Plan> CheckedPlan<P> {
    /// Checks `plans`, which are the plans of every module that one call
    /// generates, and collects their items. An installer runs its own checks
    /// that do not read the items before it calls this function.
    ///
    /// # Errors
    ///
    /// Returns the first error of a check or of a plugin, in the order that the
    /// [module docs](self) give.
    pub(crate) fn of_modules(plans: impl IntoIterator<Item = P>) -> io::Result<Vec<Self>> {
        let plans: Vec<P> = plans.into_iter().collect();
        for plan in &plans {
            plan.check()?;
        }
        let checked = plans
            .into_iter()
            .map(|plan| {
                let items = plan.collect_items()?.into();
                Ok(Self { plan, items })
            })
            .collect::<io::Result<Vec<_>>>()?;
        for Self { plan, items } in &checked {
            plan.check_items(items)?;
        }
        Ok(checked)
    }

    /// Does the same as [`of_modules`](Self::of_modules) for one module.
    ///
    /// # Errors
    ///
    /// See [`of_modules`](Self::of_modules).
    pub(crate) fn of_module(plan: P) -> io::Result<Self> {
        Self::of_modules([plan]).map(|mut checked| checked.remove(0))
    }
}

impl<P> CheckedPlan<P> {
    /// The items that the plugins add to the module.
    pub(crate) const fn items(&self) -> &Arc<[PluginItem]> {
        &self.items
    }
}

impl<P> Deref for CheckedPlan<P> {
    type Target = P;

    fn deref(&self) -> &P {
        &self.plan
    }
}
