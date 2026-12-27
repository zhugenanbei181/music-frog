//! Behavior cases for auth.
//! test-intent: behavior

use super::*;
#[cfg(unix)]
use std::fs::{Permissions, metadata, set_permissions, write};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[test]
fn test_auth_token_operations() {
    let token1 = AuthToken::generate().expect("OS randomness is required for IPC authentication");
    let token2 = AuthToken::generate().expect("OS randomness is required for IPC authentication");
    assert_eq!(token1.secret().len(), 64);
    assert!(token1.secret().bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_ne!(token1.secret(), token2.secret());
    assert!(token1.verify(token1.secret()));
    assert!(!token1.verify(token2.secret()));
    assert!(!token1.verify("invalid_token_candidate"));

    let manual = AuthToken::new("my-custom-shared-secret");
    assert_eq!(manual.secret(), "my-custom-shared-secret");
    assert!(manual.verify("my-custom-shared-secret"));
}

#[tokio::test]
async fn test_auth_token_file_save_and_load() {
    let temp_dir = TempDir::new().unwrap();
    let token_path = temp_dir.path().join("nested").join("service.token");
    let token = AuthToken::generate().expect("OS randomness is required for IPC authentication");

    token
        .save_to_file(&token_path)
        .await
        .expect("Failed to save auth token");
    assert!(token_path.exists());

    let loaded = AuthToken::load_from_file(&token_path)
        .await
        .expect("Failed to load auth token");
    assert_eq!(token.secret(), loaded.secret());
    assert!(loaded.verify(token.secret()));
}

#[cfg(unix)]
#[tokio::test]
async fn test_auth_token_file_permissions_are_restrictive() {
    let temp_dir = TempDir::new().unwrap();
    let token_path = temp_dir.path().join("service.token");
    let token = AuthToken::new("test-token");

    write(&token_path, "old-token").unwrap();
    set_permissions(&token_path, Permissions::from_mode(0o644)).unwrap();

    token.save_to_file(&token_path).await.unwrap();

    let mode = metadata(token_path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}
