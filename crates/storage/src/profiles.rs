use std::path::PathBuf;

use quay_core::{Profile, Secret};
use uuid::Uuid;

use crate::{SecretKey, Storage, StorageError};

impl Storage {
    /// Every saved connection, in the order they were added.
    pub fn profiles(&self) -> Vec<Profile> {
        self.read(&self.profiles_file()).unwrap_or_default()
    }

    /// Adds a connection, or replaces the one with the same id.
    pub fn save_profile(&self, profile: &Profile) -> Result<(), StorageError> {
        self.update(&self.profiles_file(), |profiles: &mut Vec<Profile>| {
            match profiles.iter_mut().find(|saved| saved.id == profile.id) {
                Some(saved) => profile.clone_into(saved),
                None => profiles.push(profile.clone()),
            }
        })
    }

    /// Changes a saved connection without losing what another window changed. Does nothing once it is gone.
    pub fn change_profile(&self, id: Uuid, change: impl FnOnce(&mut Profile)) -> Result<(), StorageError> {
        self.update(&self.profiles_file(), |profiles: &mut Vec<Profile>| {
            if let Some(profile) = profiles.iter_mut().find(|profile| profile.id == id) {
                change(profile);
            }
        })
    }

    /// Forgets a connection and its password. The password goes first, so none is left without a connection.
    pub fn remove_profile(&self, id: Uuid) -> Result<(), StorageError> {
        self.secrets().remove(&SecretKey { profile: id })?;
        self.update(&self.profiles_file(), |profiles: &mut Vec<Profile>| {
            profiles.retain(|profile| profile.id != id);
        })
    }

    pub fn password(&self, id: Uuid) -> Result<Option<Secret>, StorageError> {
        let password = self.secrets().get(&SecretKey { profile: id })?;
        Ok(password.map(Secret::new))
    }

    pub fn save_password(&self, id: Uuid, password: &Secret) -> Result<(), StorageError> {
        self.secrets().set(&SecretKey { profile: id }, password.expose())
    }

    pub fn forget_password(&self, id: Uuid) -> Result<(), StorageError> {
        self.secrets().remove(&SecretKey { profile: id })
    }

    fn profiles_file(&self) -> PathBuf {
        self.file("connections.json")
    }
}

#[cfg(test)]
#[path = "../tests/profiles.rs"]
mod tests;
