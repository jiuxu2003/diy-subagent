use std::{collections::HashMap, path::PathBuf, sync::Arc};

use parking_lot::Mutex;
use uuid::Uuid;

use crate::{
    domain::{
        agents::{AgentPlatform, DeletePlanToken, DirectoryScope, SourceId, SourceRevision},
        ports::Clock,
    },
    error::{AppError, AppErrorKind, RecoveryAction},
};

const DELETE_PLAN_TTL_MS: i64 = 10 * 60 * 1_000;

#[derive(Debug, Clone)]
pub struct StoredDeletePlan {
    pub source_id: SourceId,
    pub platform: AgentPlatform,
    pub scope: DirectoryScope,
    pub root: PathBuf,
    pub target: PathBuf,
    pub expected_revision: SourceRevision,
    pub expires_at_ms: i64,
}

pub struct DeletePlanStore {
    plans: Mutex<HashMap<String, StoredDeletePlan>>,
    clock: Arc<dyn Clock>,
}

impl DeletePlanStore {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            plans: Mutex::new(HashMap::new()),
            clock,
        }
    }

    pub fn create(&self, mut plan: StoredDeletePlan) -> (DeletePlanToken, i64) {
        let token = DeletePlanToken(Uuid::new_v4().to_string());
        let expires_at_ms = self.clock.now_ms().saturating_add(DELETE_PLAN_TTL_MS);
        plan.expires_at_ms = expires_at_ms;
        self.plans.lock().insert(token.0.clone(), plan);
        (token, expires_at_ms)
    }

    pub fn take(&self, token: &DeletePlanToken) -> Result<StoredDeletePlan, AppError> {
        let plan = self.plans.lock().remove(&token.0).ok_or_else(|| {
            AppError::new(
                AppErrorKind::PreviewInvalid,
                "删除预览已失效或已被使用，请重新检查。",
            )
            .with_recovery(RecoveryAction::RecreatePreview)
        })?;
        if plan.expires_at_ms <= self.clock.now_ms() {
            return Err(AppError::new(
                AppErrorKind::PreviewExpired,
                "删除预览已超过 10 分钟有效期，请重新检查。",
            )
            .with_recovery(RecoveryAction::RecreatePreview));
        }
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicI64, Ordering};

    use super::*;

    struct TestClock {
        now_ms: AtomicI64,
    }

    impl TestClock {
        fn new(now_ms: i64) -> Self {
            Self {
                now_ms: AtomicI64::new(now_ms),
            }
        }

        fn set(&self, now_ms: i64) {
            self.now_ms.store(now_ms, Ordering::SeqCst);
        }
    }

    impl Clock for TestClock {
        fn now_ms(&self) -> i64 {
            self.now_ms.load(Ordering::SeqCst)
        }
    }

    fn plan() -> StoredDeletePlan {
        StoredDeletePlan {
            source_id: SourceId("source-id".to_owned()),
            platform: AgentPlatform::Codex,
            scope: DirectoryScope::Personal,
            root: PathBuf::from("/tmp/codex-agents"),
            target: PathBuf::from("/tmp/codex-agents/example.toml"),
            expected_revision: SourceRevision("revision".to_owned()),
            expires_at_ms: 0,
        }
    }

    #[test]
    fn delete_plan_tokens_are_single_use() {
        let store = DeletePlanStore::new(Arc::new(TestClock::new(1_000)));
        let (token, _) = store.create(plan());

        store.take(&token).expect("first token use succeeds");
        let error = store.take(&token).expect_err("second token use fails");

        assert_eq!(error.kind, AppErrorKind::PreviewInvalid);
        assert_eq!(error.recovery, Some(RecoveryAction::RecreatePreview));
    }

    #[test]
    fn delete_plan_expires_at_the_exact_ttl_boundary() {
        let clock = Arc::new(TestClock::new(1_000));
        let store = DeletePlanStore::new(clock.clone());
        let (token, expires_at_ms) = store.create(plan());
        clock.set(expires_at_ms);

        let error = store.take(&token).expect_err("boundary token is expired");

        assert_eq!(error.kind, AppErrorKind::PreviewExpired);
    }

    #[test]
    fn tampered_token_does_not_consume_the_valid_delete_plan() {
        let store = DeletePlanStore::new(Arc::new(TestClock::new(1_000)));
        let (token, _) = store.create(plan());
        let tampered = DeletePlanToken("tampered-token".to_owned());

        let error = store
            .take(&tampered)
            .expect_err("tampered token is rejected");

        assert_eq!(error.kind, AppErrorKind::PreviewInvalid);
        store.take(&token).expect("valid token remains available");
    }
}
