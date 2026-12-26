//! Bounded host dispatch. No active grant means no GitHub request or source read.
use super::*;
use std::sync::Arc;
pub const CHECKS_ONLY_ORIGIN: &str = "https://github.com";
pub(super) const CHECKS_ONLY_TITLE: &str = "Architectural review · static evidence";
#[derive(Debug, PartialEq, Eq)]
pub enum DispatchOutcome {
    Inactive,
    Idle,
    Analyzed,
    Delivered,
    Deferred,
}
pub struct AppDispatcher {
    queue: Arc<AppExecutionQueue>,
    budget: Arc<AppRequestBudget>,
    inbox: Option<Arc<AppWebhookInbox>>,
    broker: Arc<GitHubInstallationBroker>,
    worker: Arc<dyn AppPrWorker>,
    destination: Destination,
    admission: Mutex<()>,
}
enum Destination {
    Reports {
        store: Arc<AppReportStore>,
        readback: Arc<dyn AppReportReadback>,
        signer: Arc<AppReceiptSigner>,
        origin: String,
    },
    Checks {
        installation: i64,
        repository: i64,
    },
}
pub struct AppDispatchConfig {
    pub queue: Arc<AppExecutionQueue>,
    pub budget: Arc<AppRequestBudget>,
    pub inbox: Option<Arc<AppWebhookInbox>>,
    pub broker: Arc<GitHubInstallationBroker>,
    pub worker: Arc<dyn AppPrWorker>,
    pub reports: Arc<AppReportStore>,
    pub readback: Arc<dyn AppReportReadback>,
    pub signer: Arc<AppReceiptSigner>,
    pub report_origin: String,
}
pub struct ChecksOnlyDispatchConfig {
    pub queue: Arc<AppExecutionQueue>,
    pub budget: Arc<AppRequestBudget>,
    pub broker: GitHubInstallationBroker,
    pub worker: Arc<dyn AppPrWorker>,
    pub installation_id: i64,
    pub repository_id: i64,
}
impl AppDispatcher {
    pub fn new(config: AppDispatchConfig) -> Result<Self> {
        SetupConfig::new(1, "dispatch".into(), config.report_origin.clone())?;
        if config.report_origin == CHECKS_ONLY_ORIGIN {
            return Err(SetupError::Invalid);
        }
        Ok(Self {
            queue: config.queue,
            budget: config.budget,
            inbox: config.inbox,
            broker: config.broker,
            worker: config.worker,
            destination: Destination::Reports {
                store: config.reports,
                readback: config.readback,
                signer: config.signer,
                origin: config.report_origin,
            },
            admission: Mutex::new(()),
        })
    }
    pub fn new_checks_only(config: ChecksOnlyDispatchConfig) -> Result<Self> {
        let (installation, repository) = (config.installation_id, config.repository_id);
        config.queue.checks_only_scope(installation, repository)?;
        Ok(Self {
            queue: config.queue,
            budget: config.budget,
            inbox: None,
            broker: Arc::new(config.broker.restrict_to(installation, repository)),
            worker: config.worker,
            destination: Destination::Checks {
                installation,
                repository,
            },
            admission: Mutex::new(()),
        })
    }
    /// One notification and at most one work/delivery item. Caller provides the
    /// periodic timer; finite methods keep shutdown between passes predictable.
    pub fn tick(&self) -> Result<DispatchOutcome> {
        let _guard = self
            .admission
            .try_lock()
            .map_err(|_| SetupError::Capacity)?;
        match &self.destination {
            Destination::Reports { store, .. } => {
                store.maintain(2)?;
            }
            Destination::Checks {
                installation,
                repository,
            } => {
                self.queue.checks_only_scope(*installation, *repository)?;
            }
        }
        if !self.queue.has_enabled_repository()? {
            return Ok(DispatchOutcome::Inactive);
        }
        // Discovery/status faults must not starve already-admitted deterministic work.
        let mut auxiliary_deferred = self.queue.discover_one(&self.budget, &self.broker).is_err();
        let notification = match &self.inbox {
            Some(inbox) => inbox.claim()?.map(|n| (inbox, n)),
            None => None,
        };
        if let Some((inbox, n)) = notification {
            let target = if n.pr_number.is_some() {
                n.pr_number
            } else {
                self.queue.tracked_check(&n)?
            };
            if let (Some(repository), Some(pr)) = (n.repository_id, target) {
                match self
                    .queue
                    .installation_policy(n.installation_id, repository)
                {
                    Ok(policy) => {
                        self.budget.reserve(
                            n.installation_id,
                            &digest(&n.delivery_id),
                            10,
                            true,
                        )?;
                        let _requests = self.broker.begin_pass(10)?;
                        let session = self.broker.session(n.installation_id, &policy.repository)?;
                        let result = if n.event == "check_run" {
                            // Persist the idempotent fresh comparison before acknowledging.
                            let value = self.queue.reconcile(
                                n.installation_id,
                                repository,
                                pr,
                                &session,
                            )?;
                            inbox.finish(&n)?;
                            Ok(value)
                        } else {
                            self.queue.reconcile_notification(&n, &session)
                        };
                        match result {
                            Ok(_) => {}
                            Err(SetupError::Invalid) => {
                                inbox.finish(&n)?;
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    Err(SetupError::Denied) => {
                        let _ = inbox.finish(&n);
                    }
                    Err(e) => return Err(e),
                }
            } else {
                let _ = inbox.finish(&n);
            }
        }
        if let Some(id) = self.queue.pending_progress()? {
            auxiliary_deferred |= self.progress(&id).is_err();
        }
        let lease = if self.queue.analysis_turn()? {
            self.queue.claim()?
        } else {
            None
        };
        if lease.is_none() && matches!(self.destination, Destination::Reports { .. }) {
            if let Some(id) = self.queue.pending_delivery()?.first() {
                self.queue.begin_delivery(id)?;
                let result = self.deliver(id);
                if result.is_err() {
                    self.queue.defer_delivery(id)?;
                    return Ok(DispatchOutcome::Deferred);
                }
                return Ok(DispatchOutcome::Delivered);
            }
        }
        let Some(lease) = (match lease {
            Some(lease) => Some(lease),
            None => self.queue.claim()?,
        }) else {
            let outcome = self.repair_one()?;
            return Ok(if auxiliary_deferred && outcome == DispatchOutcome::Idle {
                DispatchOutcome::Deferred
            } else {
                outcome
            });
        };
        // A failed status write never blocks the scoped native analysis. The
        // durable progress outbox and normal final delivery repair the same check.
        let _ = self.progress(&lease.input.id()?);
        let result = (|| {
            let (policy, context) = self.queue.work_configuration(&lease)?;
            self.budget
                .reserve(lease.input.installation_id, &lease.input.id()?, 80, false)?;
            let _requests = self.broker.begin_pass(80)?;
            if self.worker.engine_digest() != lease.input.engine_digest {
                return Err(SetupError::Denied);
            }
            let session = self
                .broker
                .session(lease.input.installation_id, &policy.repository)?;
            if session.current_pr(
                lease.input.installation_id,
                lease.input.repository_id,
                lease.input.comparison.number,
            )? != lease.input.comparison
            {
                return Err(SetupError::Conflict);
            }
            let request = session.fetch_pr_objects(&lease.input, policy.clone(), context)?;
            // The token-bearing session is discarded before entering the worker.
            drop(session);
            let bundle = self.worker.analyze(&request)?;
            drop(request);
            let session = self
                .broker
                .session(lease.input.installation_id, &policy.repository)?;
            match &self.destination {
                Destination::Reports {
                    store,
                    signer,
                    origin,
                    ..
                } => {
                    store.stage_bytes(&bundle)?;
                    self.queue.stage(
                        &lease,
                        &bundle,
                        &bundle.manifest.engine,
                        origin,
                        signer,
                        &session,
                    )?;
                    Ok(DispatchOutcome::Analyzed)
                }
                Destination::Checks { .. } => {
                    self.queue
                        .complete_native_check(&lease, &bundle, &session, &session)?;
                    Ok(DispatchOutcome::Delivered)
                }
            }
        })();
        match result {
            Ok(outcome) => Ok(outcome),
            Err(e) => {
                let _ = self.queue.fail(
                    &lease,
                    matches!(e, SetupError::Unavailable | SetupError::Capacity),
                );
                Err(e)
            }
        }
    }
    fn repair_one(&self) -> Result<DispatchOutcome> {
        let Some((installation, repository, pr)) = self.queue.claim_reconciliation()? else {
            return Ok(DispatchOutcome::Idle);
        };
        let policy = match self.queue.installation_policy(installation, repository) {
            Ok(p) => p,
            Err(SetupError::Denied) => return Ok(DispatchOutcome::Idle),
            Err(e) => return Err(e),
        };
        let scope = digest(&format!("repair:{repository}:{pr}:{}", now()? / 600));
        self.budget.reserve(installation, &scope, 10, true)?;
        let _requests = self.broker.begin_pass(10)?;
        let session = self.broker.session(installation, &policy.repository)?;
        match self.queue.reconcile(installation, repository, pr, &session) {
            Ok(_) | Err(SetupError::Conflict) => Ok(DispatchOutcome::Idle),
            Err(e) => Err(e),
        }
    }
    fn progress(&self, id: &str) -> Result<()> {
        let (input, policy) = self.queue.progress_configuration(id)?;
        let result = (|| {
            self.budget.reserve(input.installation_id, id, 12, false)?;
            let _requests = self.broker.begin_pass(12)?;
            let session = self
                .broker
                .session(input.installation_id, &policy.repository)?;
            self.queue.deliver_progress(id, &session, &session)?;
            Ok(())
        })();
        if result.is_err() {
            self.queue.backoff_progress(id)?;
        }
        result
    }
    fn deliver(&self, id: &str) -> Result<()> {
        let Destination::Reports {
            store,
            readback,
            signer,
            ..
        } = &self.destination
        else {
            return Err(SetupError::Denied);
        };
        let (input, policy) = self.queue.delivery_configuration(id, signer.public_key())?;
        self.budget.reserve(input.installation_id, id, 32, false)?;
        let _requests = self.broker.begin_pass(32)?;
        let session = self
            .broker
            .session(input.installation_id, &policy.repository)?;
        store.expose(id, &session)?;
        let receipt = self.queue.intent(id, signer.public_key())?;
        drop(session);
        let bundle = readback.readback(&receipt)?;
        let session = self
            .broker
            .session(input.installation_id, &policy.repository)?;
        self.queue
            .confirm_readback(id, signer.public_key(), &bundle, &session)?;
        self.queue
            .deliver(id, signer.public_key(), &session, &session)?;
        Ok(())
    }
}
