//! Textos guardados por clave. En Web usa el almacenamiento del navegador;
//! fuera de ella (solo desarrollo y pruebas) vive en memoria.

#[cfg(target_arch = "wasm32")]
mod backend {
    fn local() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    pub fn load(key: &str) -> Option<String> {
        local()?.get_item(key).ok().flatten()
    }

    pub fn store(key: &str, value: &str) -> bool {
        local().is_some_and(|s| s.set_item(key, value).is_ok())
    }

    pub fn remove(key: &str) {
        if let Some(storage) = local() {
            // Si falla, la partida simplemente sigue ahí.
            let _ = storage.remove_item(key);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod backend {
    use std::{cell::RefCell, collections::HashMap};

    thread_local! {
        static MEMORY: RefCell<HashMap<String, String>> = RefCell::default();
    }

    pub fn load(key: &str) -> Option<String> {
        MEMORY.with_borrow(|m| m.get(key).cloned())
    }

    pub fn store(key: &str, value: &str) -> bool {
        MEMORY.with_borrow_mut(|m| m.insert(key.into(), value.into()));
        true
    }

    pub fn remove(key: &str) {
        MEMORY.with_borrow_mut(|m| m.remove(key));
    }
}

pub use backend::{load, remove, store};
