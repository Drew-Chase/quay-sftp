# quay_storage

Local app data: settings, saved connections, trusted servers, the window, the panel layout and passwords.

The files are in the system's local app data folder, or in `QUAY_DATA_DIR` when it is set. Each file is
`{ "version": 1, "data": ... }`.

```
settings.json
connections.json
trusted-servers.json
window.json
layout.json
.lock
```

- Passwords go to the system keychain, or last for the session when there is none or `QUAY_SECRETS=session` is set.
  `secrets().persists()` tells which.
- Every call reads or writes files, and a keychain can wait for the user, so call it from a background thread.
- One lock file guards every read and change, so two running copies of the app don't lose each other's changes.
- Files are replaced by rename, so a reader never sees half of one.
- A damaged file, or one from another format version, is renamed to `*.bad`. A file that can't be read at all is left
  alone: reading gives defaults and saving fails, so good data isn't overwritten.
- Errors from the keychain are rebuilt as text, because some of them carry the secret.
