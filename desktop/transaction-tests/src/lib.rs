#![allow(dead_code)]
#[path = "../../src-tauri/src/transaction.rs"]
mod transaction;
#[path = "../../src-tauri/src/transaction_journal.rs"]
mod transaction_journal;

#[path = "../../src-tauri/src/publication.rs"]
mod publication;

#[path = "../../src-tauri/src/install_transaction.rs"]
mod install_transaction;

#[path = "../../src-tauri/src/destination.rs"]
mod destination;

#[path = "../../src-tauri/src/recovery_store.rs"]
mod recovery_store;

#[path = "../../src-tauri/src/owned_stage.rs"]
mod owned_stage;

#[path = "../../src-tauri/src/limits.rs"]
mod limits;

#[path = "../../src-tauri/src/inventory_route.rs"]
mod inventory_route;
