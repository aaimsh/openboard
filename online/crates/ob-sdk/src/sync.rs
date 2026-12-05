//! A replica of one workspace kept current from the live connection: the snapshot, then every
//! event through the shared reducer. Granted projects and channels are fetched as bundles; `resync`
//! and an import reload the snapshot. The app's store and the scenario tests use the same loop.
use ob_shared::records::{ChannelBundle, ProjectBundle, Snapshot};
use ob_shared::replica::{Applied, add_bundle, add_channel_bundle, apply};
use ob_shared::wire::ServerFrame;
use uuid::Uuid;

use crate::rest::{Client, SdkError};
use crate::ws::{Connection, Ended};

pub struct Synced {
    pub client: Client,
    pub ws: Uuid,
    pub snapshot: Snapshot,
}

/// What reading one frame did.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Applied,
    /// Nothing to apply (hello, pong, live frames, unknown kinds).
    Idle,
    /// The snapshot was reloaded and the connection resumed from it.
    Reloaded,
    Ended(Ended),
}

impl Synced {
    pub async fn load(client: Client, ws: Uuid) -> Result<Self, SdkError> {
        let snapshot = client.get(&format!("/workspaces/{ws}/snapshot")).await?;
        Ok(Self { client, ws, snapshot })
    }

    /// Opens the live connection and resumes from the replica's cursor.
    pub async fn connect(&self) -> Result<Connection, SdkError> {
        let mut conn = self.client.connect(self.ws).await?;
        conn.resume(self.snapshot.head_seq).await?;
        Ok(conn)
    }

    async fn reload(&mut self, conn: &mut Connection) -> Result<(), SdkError> {
        self.snapshot = self.client.get(&format!("/workspaces/{}/snapshot", self.ws)).await?;
        conn.resume(self.snapshot.head_seq).await
    }

    /// Reads and applies one frame.
    pub async fn step(&mut self, conn: &mut Connection) -> Result<Step, SdkError> {
        let frame = match conn.next().await {
            Ok(frame) => frame,
            Err(ended) => return Ok(Step::Ended(ended)),
        };
        match frame {
            ServerFrame::Ev(ev) => match apply(&mut self.snapshot, &ev) {
                Applied::Done => Ok(Step::Applied),
                Applied::Ignored => Ok(Step::Idle),
                Applied::NeedsProject(project) => {
                    match self.client.get::<ProjectBundle>(&format!("/projects/{project}/snapshot")).await {
                        Ok(bundle) => add_bundle(&mut self.snapshot, bundle),
                        // Access went again before the bundle came: the revoke event follows.
                        Err(e) if e.status() == Some(404) => return Ok(Step::Idle),
                        Err(e) => return Err(e),
                    }
                    Ok(Step::Applied)
                }
                Applied::NeedsChannel(channel) => {
                    match self.client.get::<ChannelBundle>(&format!("/channels/{channel}")).await {
                        Ok(bundle) => add_channel_bundle(&mut self.snapshot, bundle),
                        Err(e) if e.status() == Some(404) => return Ok(Step::Idle),
                        Err(e) => return Err(e),
                    }
                    Ok(Step::Applied)
                }
                Applied::NeedsResync | Applied::Malformed(_) => {
                    self.reload(conn).await?;
                    Ok(Step::Reloaded)
                }
            },
            ServerFrame::Resync { .. } => {
                self.reload(conn).await?;
                Ok(Step::Reloaded)
            }
            _ => Ok(Step::Idle),
        }
    }
}
