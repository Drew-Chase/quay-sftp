use gpui_kit::{App, Context};
use quay_core::{Profile, Secret};
use quay_storage::{Storage, StorageError, Uuid};
use quay_ui::toast::{self, Toast};

use crate::services::Services;

/// The saved connections, newest first.
pub struct Profiles {
    services: Services,
    all: Vec<Profile>,
}

impl Profiles {
    pub fn new(services: Services, all: Vec<Profile>) -> Self {
        let mut profiles = Self { services, all };
        profiles.sort();
        profiles
    }

    pub fn all(&self) -> &[Profile] {
        &self.all
    }

    pub fn find(&self, id: Uuid) -> Option<&Profile> {
        self.all.iter().find(|profile| profile.id == id)
    }

    fn sort(&mut self) {
        self.all.sort_by(|left, right| {
            let by_use = right.last_used.cmp(&left.last_used);
            by_use.then_with(|| left.title().to_lowercase().cmp(&right.title().to_lowercase()))
        });
    }

    pub fn save(&mut self, profile: Profile, cx: &mut Context<Self>) {
        self.all.retain(|other| other.id != profile.id);
        self.all.push(profile.clone());
        self.sort();
        self.store("The connection could not be saved", cx, move |storage| {
            storage.save_profile(&profile)
        });
    }

    /// Changes a saved connection. One that isn't saved stays that way.
    pub fn change(&mut self, id: Uuid, change: impl Fn(&mut Profile) + Send + 'static, cx: &mut Context<Self>) {
        let Some(profile) = self.all.iter_mut().find(|profile| profile.id == id) else {
            return;
        };
        change(profile);
        self.sort();
        self.store("The connection could not be saved", cx, move |storage| {
            storage.change_profile(id, change)
        });
    }

    /// Forgets the connection and its password.
    pub fn remove(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.all.retain(|profile| profile.id != id);
        self.store("The connection could not be removed", cx, move |storage| {
            storage.remove_profile(id)
        });
    }

    pub fn save_password(&self, id: Uuid, password: Secret, cx: &mut Context<Self>) {
        self.store("The password could not be saved", cx, move |storage| {
            storage.save_password(id, &password)
        });
    }

    pub fn forget_password(&self, id: Uuid, cx: &mut Context<Self>) {
        self.store("The password could not be removed", cx, move |storage| {
            storage.forget_password(id)
        });
    }

    /// The saved password, or nothing when there is none or it can't be read.
    pub fn password(&self, id: Uuid, _: &App) -> impl Future<Output = Option<Secret>> + use<> {
        let reading = self.services.with_storage(move |storage| storage.password(id));
        async move {
            match reading.wait().await? {
                Ok(password) => password,
                Err(error) => {
                    tracing::warn!("the saved password could not be read: {error}");
                    None
                }
            }
        }
    }

    fn store(
        &self,
        problem: &'static str,
        cx: &mut Context<Self>,
        write: impl FnOnce(&Storage) -> Result<(), StorageError> + Send + 'static,
    ) {
        let writing = self.services.with_storage(write);
        cx.spawn(async move |_, cx| {
            if let Some(Err(error)) = writing.wait().await {
                cx.update(|cx| toast::show(Toast::error(format!("{problem}: {error}")), cx));
            }
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
#[path = "../../tests/state/profiles.rs"]
mod tests;
