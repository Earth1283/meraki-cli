use std::path::PathBuf;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::api::types::{
    Assignment, FullDataset, LoginOutcome, PendingMfa, QuizQuestion, QuizSubmissionResult, Rubric,
    RubricScore, SubmissionAnnotation,
};
use crate::api::MerakiClient;
use crate::auth::Session;
use crate::config::AppConfig;
use crate::domain::drafts::DraftStore;
use crate::domain::snapshot::SnapshotStore;
use crate::repl::{eval_repl_line, ReplContext, ReplOutput};

#[derive(Debug)]
pub enum WorkerCmd {
    LoadSnapshot,
    RefreshAll,
    Login {
        email: String,
        password: String,
        invisible: bool,
    },
    VerifyMfa {
        pending: PendingMfa,
        code: String,
    },
    Logout {
        local_only: bool,
    },
    TurnIn {
        assignment: Assignment,
        student_id: String,
        body: String,
        file_path: Option<PathBuf>,
        is_final: bool,
    },
    SaveDraft {
        assignment: Assignment,
        student_id: String,
        body: String,
        file_path: Option<PathBuf>,
        cloud: bool,
    },
    SendMessage {
        recipient_id: String,
        subject: String,
        body: String,
        notify: bool,
    },
    MarkRead {
        message_ids: Vec<String>,
    },
    CreateCheckin {
        student_id: String,
        mood: i32,
        note: Option<String>,
        date: String,
    },
    AddPortfolio {
        student_id: String,
        title: String,
        description: Option<String>,
        link: Option<String>,
    },
    DeletePortfolio {
        id: String,
    },
    DownloadFile {
        storage_path: String,
        dest: PathBuf,
    },
    LoadAnnotations {
        submission_id: String,
    },
    LoadRubric {
        rubric_id: String,
        assignment_id: String,
    },
    LoadQuiz {
        assessment_id: String,
    },
    SubmitQuiz {
        assessment_id: String,
        answers: Vec<(String, usize)>,
    },
    RunRepl {
        line: String,
        dataset: Option<Box<FullDataset>>,
    },
}

#[derive(Debug)]
pub enum WorkerEvent {
    SnapshotLoaded(FullDataset),
    DatasetUpdated(FullDataset),
    SignedIn(Session),
    MfaRequired(PendingMfa),
    LoggedOut,
    AnnotationsLoaded {
        submission_id: String,
        annotations: Vec<SubmissionAnnotation>,
    },
    RubricLoaded {
        assignment_id: String,
        rubric: Option<Rubric>,
        score: Option<RubricScore>,
    },
    QuizLoaded {
        assessment_id: String,
        questions: Vec<QuizQuestion>,
    },
    QuizSubmitted {
        assessment_id: String,
        result: QuizSubmissionResult,
    },
    ReplResult {
        output: ReplOutput,
        dataset: Option<FullDataset>,
    },
    Toast {
        message: String,
        is_error: bool,
    },
    AuthExpired,
    BusyDone,
}

pub fn spawn_worker(
    client: MerakiClient,
    mut config: AppConfig,
    config_path: PathBuf,
) -> (UnboundedSender<WorkerCmd>, UnboundedReceiver<WorkerEvent>) {
    let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::unbounded_channel::<WorkerCmd>();
    let (ev_tx, ev_rx) = tokio::sync::mpsc::unbounded_channel::<WorkerEvent>();

    tokio::spawn(async move {
        while let Some(cmd) = cmd_rx.recv().await {
            match cmd {
                WorkerCmd::LoadSnapshot => {
                    if let Some(sess) = client.get_session() {
                        if let Ok(Some(ds)) = SnapshotStore::default_store().load(&sess.user_id) {
                            let _ = ev_tx.send(WorkerEvent::SnapshotLoaded(ds));
                        }
                    }
                }
                WorkerCmd::RefreshAll => {
                    let _ = client.refresh_session_if_due(300).await;
                    match client.fetch_full_dataset().await {
                        Ok(ds) => {
                            let _ = SnapshotStore::default_store().save(&ds.own_user_id, &ds);
                            let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                        }
                        Err(e) if e.is_auth_expired() => {
                            let _ = client.local_logout();
                            let _ = ev_tx.send(WorkerEvent::AuthExpired);
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Refresh failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::Login {
                    email,
                    password,
                    invisible,
                } => {
                    match client.login(&email, &password, invisible).await {
                        Ok(LoginOutcome::SignedIn(s)) => {
                            let _ = ev_tx.send(WorkerEvent::SignedIn(s));
                            if let Ok(ds) = client.fetch_full_dataset().await {
                                let _ = SnapshotStore::default_store().save(&ds.own_user_id, &ds);
                                let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                            }
                        }
                        Ok(LoginOutcome::MfaRequired(p)) => {
                            let _ = ev_tx.send(WorkerEvent::MfaRequired(p));
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Login failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::VerifyMfa { pending, code } => {
                    match client.verify_login_code(&pending, &code).await {
                        Ok(s) => {
                            let _ = ev_tx.send(WorkerEvent::SignedIn(s));
                            if let Ok(ds) = client.fetch_full_dataset().await {
                                let _ = SnapshotStore::default_store().save(&ds.own_user_id, &ds);
                                let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                            }
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("2FA failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::Logout { local_only } => {
                    let uid = client.get_session().map(|s| s.user_id);
                    let _ = client.sign_out(local_only).await;
                    if let Some(uid) = uid {
                        let _ = SnapshotStore::default_store().clear(&uid);
                    }
                    let _ = ev_tx.send(WorkerEvent::LoggedOut);
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::TurnIn {
                    assignment,
                    student_id,
                    body,
                    file_path,
                    is_final,
                } => {
                    match client
                        .turn_in_assignment(
                            &assignment,
                            &student_id,
                            &body,
                            file_path.as_deref(),
                            is_final,
                        )
                        .await
                    {
                        Ok(_) => {
                            if let Some(s) = client.get_session() {
                                let _ =
                                    DraftStore::default_store().remove(&s.user_id, &assignment.id);
                            }
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: if is_final {
                                    format!("Turned in '{}'", assignment.title)
                                } else {
                                    format!("Saved draft for '{}'", assignment.title)
                                },
                                is_error: false,
                            });
                            if let Ok(ds) = client.fetch_full_dataset().await {
                                let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                            }
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Turn-in failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::SaveDraft {
                    assignment,
                    student_id,
                    body,
                    file_path,
                    cloud,
                } => {
                    let uid = client
                        .get_session()
                        .map(|s| s.user_id)
                        .unwrap_or_default();
                    let cloud_res = if cloud {
                        client
                            .save_cloud_draft(&assignment, &student_id, &body, file_path.as_deref())
                            .await
                            .map(|_| ())
                    } else {
                        Ok(())
                    };
                    let _ = DraftStore::default_store().save_text(
                        &uid,
                        &assignment.id,
                        body,
                        file_path.as_ref().map(|p| p.display().to_string()),
                        !cloud,
                        if cloud && cloud_res.is_ok() {
                            Some(chrono::Utc::now().timestamp())
                        } else {
                            None
                        },
                    );
                    match cloud_res {
                        Ok(()) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!(
                                    "Draft saved {}",
                                    if cloud { "(local + cloud)" } else { "(local)" }
                                ),
                                is_error: false,
                            });
                            if cloud {
                                if let Ok(ds) = client.fetch_full_dataset().await {
                                    let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                                }
                            }
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Local saved, cloud failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::SendMessage {
                    recipient_id,
                    subject,
                    body,
                    notify,
                } => {
                    match client
                        .send_message(&recipient_id, &subject, &body, notify)
                        .await
                    {
                        Ok(_) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: "Message sent".into(),
                                is_error: false,
                            });
                            if let Ok(ds) = client.fetch_full_dataset().await {
                                let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                            }
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Send failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::MarkRead { message_ids } => {
                    for id in message_ids {
                        let _ = client.mark_message_read(&id).await;
                    }
                    if let Ok(ds) = client.fetch_full_dataset().await {
                        let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::CreateCheckin {
                    student_id,
                    mood,
                    note,
                    date,
                } => {
                    match client
                        .create_checkin(&student_id, mood, note.as_deref(), &date)
                        .await
                    {
                        Ok(_) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Checked in ({mood}/5)"),
                                is_error: false,
                            });
                            if let Ok(ds) = client.fetch_full_dataset().await {
                                let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                            }
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Check-in failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::AddPortfolio {
                    student_id,
                    title,
                    description,
                    link,
                } => {
                    match client
                        .add_portfolio_item(
                            &student_id,
                            &title,
                            description.as_deref(),
                            link.as_deref(),
                        )
                        .await
                    {
                        Ok(_) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Added '{title}'"),
                                is_error: false,
                            });
                            if let Ok(ds) = client.fetch_full_dataset().await {
                                let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                            }
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Portfolio add failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::DeletePortfolio { id } => {
                    match client.delete_portfolio_item(&id).await {
                        Ok(()) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: "Removed portfolio item".into(),
                                is_error: false,
                            });
                            if let Ok(ds) = client.fetch_full_dataset().await {
                                let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                            }
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Delete failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::DownloadFile { storage_path, dest } => {
                    match client.download_file(&storage_path, &dest).await {
                        Ok(bytes) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Saved {} ({bytes} B)", dest.display()),
                                is_error: false,
                            });
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Download failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::LoadAnnotations { submission_id } => {
                    if let Ok(annotations) = client.get_submission_annotations(&submission_id).await
                    {
                        let _ = ev_tx.send(WorkerEvent::AnnotationsLoaded {
                            submission_id,
                            annotations,
                        });
                    }
                }
                WorkerCmd::LoadRubric {
                    rubric_id,
                    assignment_id,
                } => {
                    if let Ok((rubric, score)) =
                        client.get_rubric_scoring(&rubric_id, &assignment_id).await
                    {
                        let _ = ev_tx.send(WorkerEvent::RubricLoaded {
                            assignment_id,
                            rubric,
                            score,
                        });
                    }
                }
                WorkerCmd::LoadQuiz { assessment_id } => {
                    match client.get_assessment_questions(&assessment_id).await {
                        Ok(questions) => {
                            let _ = ev_tx.send(WorkerEvent::QuizLoaded {
                                assessment_id,
                                questions,
                            });
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Could not load quiz: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::SubmitQuiz {
                    assessment_id,
                    answers,
                } => {
                    match client
                        .submit_assessment_answers(&assessment_id, &answers)
                        .await
                    {
                        Ok(result) => {
                            let _ = ev_tx.send(WorkerEvent::QuizSubmitted {
                                assessment_id,
                                result,
                            });
                            if let Ok(ds) = client.fetch_full_dataset().await {
                                let _ = ev_tx.send(WorkerEvent::DatasetUpdated(ds));
                            }
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::Toast {
                                message: format!("Quiz submit failed: {e}"),
                                is_error: true,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
                WorkerCmd::RunRepl { line, dataset } => {
                    let mut dataset = dataset.map(|b| *b);
                    let mut ctx = ReplContext {
                        client: &client,
                        config: &mut config,
                        config_path: &config_path,
                        dataset: &mut dataset,
                    };
                    match eval_repl_line(&mut ctx, &line).await {
                        Ok(output) => {
                            let _ = ev_tx.send(WorkerEvent::ReplResult { output, dataset });
                        }
                        Err(e) => {
                            let _ = ev_tx.send(WorkerEvent::ReplResult {
                                output: ReplOutput::text(vec![format!("error: {e}")]),
                                dataset,
                            });
                        }
                    }
                    let _ = ev_tx.send(WorkerEvent::BusyDone);
                }
            }
        }
    });

    (cmd_tx, ev_rx)
}
