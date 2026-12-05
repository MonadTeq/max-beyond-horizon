//! The host-side desync audit and its reply handling.
//!
//! Split from `net` under HR-2.2; behaviour-neutral.

use super::*;

impl App<NetworkDispatcher> {
    /// H5: guest side of the desync audit — answer packet 23 with packet 24.
    ///
    /// `Some(reply)` for `Packet::Audit` (the comparison result is the `status`
    /// bit), `None` for everything else. `AuditDone` (49) only logs the end.
    pub(crate) fn audit_reply(&mut self, packet: &Packet) -> Option<Packet> {
        audit::audit_reply(
            self.universe.snapshot(),
            self.universe.dispatcher().local_team(),
            packet,
        )
    }
    /// H5: host side of the desync audit (packets 23/24/49, `remote.cpp:880-1428`).
    ///
    /// One unit at a time: send 23, wait for every remote team's 24 (bounded by
    /// [`audit::DESYNC_AUDIT_UNIT_TIMEOUT`]), then close the round with 49. The
    /// report file `desync-turn<turn>.txt` is written when `audit_dir` is set.
    pub(crate) async fn run_host_desync_audit<I: HostIo>(
        &mut self,
        io: &mut I,
        stats: &mut GameLoopStats,
        turn: i32,
        audit_dir: Option<&Path>,
    ) -> Result<DesyncAudit> {
        let local_team = self.universe.dispatcher().local_team();
        let own_crc = self.universe.dispatcher().crc_checksum();
        let peers: Vec<TeamId> = self
            .universe
            .dispatcher()
            .remote_teams(&self.universe)
            .map(|team| TeamId(team as u8))
            .collect();
        let peer_crc: Vec<(TeamId, u16)> = peers
            .iter()
            .map(|&team| (team, self.state_ref().team_data_crc16()[team.0 as usize]))
            .collect();
        // The oracle skips MININGST: a mine is immobile and its state is fully
        // derived from the complex totals.
        let units: Vec<UnitId> = self
            .universe
            .snapshot()
            .unit_ids_in_order()
            .into_iter()
            .filter(|&unit| {
                self.universe
                    .snapshot()
                    .unit(unit)
                    .is_some_and(|unit| unit.unit_type != UnitType::MiningStation)
            })
            .collect();

        let mut report = DesyncAudit::new(turn, peers.clone());
        // Peers that missed their packet-24 budget once are not awaited again:
        // otherwise a lost peer would multiply the per-unit timeout by the unit
        // count and the guest's audit wait (30 s) would expire first.
        let mut unresponsive: Vec<TeamId> = Vec::new();
        tracing::warn!(
            "десинк-аудит: старт (ход {}, юнитов {}, пиров {})",
            turn,
            units.len(),
            peers.len()
        );

        'units: for unit in units {
            let expected: Vec<TeamId> = peers
                .iter()
                .copied()
                .filter(|team| !unresponsive.contains(team))
                .collect();
            if expected.is_empty() {
                break;
            }
            let Some(state) = self
                .universe
                .snapshot()
                .unit(unit)
                .map(|unit| UnitState::from_unit(self.universe.snapshot(), unit))
            else {
                continue;
            };
            io.send_packet_untracked(Packet::Audit { unit, state })
                .await
                .context("desync-audit: отправка 23")?;
            report.units = report.units.saturating_add(1);

            let mut acked: Vec<TeamId> = Vec::new();
            let deadline = Instant::now() + audit::DESYNC_AUDIT_UNIT_TIMEOUT;
            while acked.len() < expected.len() {
                let now = Instant::now();
                if now >= deadline {
                    break;
                }
                let wait = (deadline - now).min(audit::DESYNC_AUDIT_EVENT_WAIT);
                match io.next_io_event(wait).await? {
                    IoEvent::Idle | IoEvent::Control | IoEvent::PeerReconnected => {}
                    IoEvent::Closed => {
                        report.aborted = true;
                        break 'units;
                    }
                    IoEvent::Disconnected | IoEvent::HostTimeout => break,
                    IoEvent::Packet(Packet::AuditAck { team, status })
                        if expected.contains(&team) && !acked.contains(&team) =>
                    {
                        acked.push(team);
                        if !status {
                            report.mismatches.push(AuditMismatch { unit, team });
                        }
                    }
                    event => {
                        if !self.handle_session_event(event, stats)? {
                            report.aborted = true;
                            break 'units;
                        }
                    }
                }
            }
            for team in expected {
                if !acked.contains(&team) {
                    unresponsive.push(team);
                    report.missing_acks = report.missing_acks.saturating_add(1);
                }
            }
        }

        if !report.aborted {
            io.send_packet_untracked(Packet::AuditDone {
                team: local_team,
                param: 1,
            })
            .await
            .context("desync-audit: отправка 49")?;
        }

        if let Some(dir) = audit_dir {
            match report.write_report(dir, own_crc, &peer_crc) {
                Ok(path) => tracing::warn!("десинк-аудит: отчёт записан в {}", path.display()),
                Err(error) => tracing::error!("десинк-аудит: не удалось записать отчёт: {error}"),
            }
        }

        Ok(report)
    }
    /// H5: guest side of the desync audit — wait for the authority's 23/49.
    ///
    /// Every 23 is compared with the local world and answered with 24; 49 (or
    /// the timeout) ends the wait. The guest does not write a report: the
    /// authority aggregates the status bits into `desync-turn<turn>.txt`.
    pub(crate) async fn wait_desync_audit<I: HostIo>(
        &mut self,
        io: &mut I,
        stats: &mut GameLoopStats,
        turn: i32,
    ) -> Result<DesyncAudit> {
        let local_team = self.universe.dispatcher().local_team();
        let mut report = DesyncAudit::new(turn, Vec::new());
        let deadline = Instant::now() + audit::DESYNC_AUDIT_TIMEOUT;
        loop {
            let now = Instant::now();
            if now >= deadline {
                report.aborted = true;
                break;
            }
            let wait = (deadline - now).min(audit::DESYNC_AUDIT_EVENT_WAIT);
            match io.next_io_event(wait).await? {
                IoEvent::Idle | IoEvent::Control | IoEvent::PeerReconnected => {}
                IoEvent::Closed => {
                    report.aborted = true;
                    break;
                }
                IoEvent::Packet(Packet::AuditDone { .. }) => break,
                IoEvent::Packet(packet @ Packet::Audit { unit, .. }) => {
                    report.units = report.units.saturating_add(1);
                    if let Some(reply) = self.audit_reply(&packet) {
                        if let Packet::AuditAck { status, .. } = &reply {
                            if !status {
                                report.mismatches.push(AuditMismatch {
                                    unit,
                                    team: local_team,
                                });
                            }
                        }
                        io.send_packet_untracked(reply)
                            .await
                            .context("desync-audit: отправка 24")?;
                    }
                }
                event => {
                    if !self.handle_session_event(event, stats)? {
                        report.aborted = true;
                        break;
                    }
                }
            }
        }
        tracing::warn!(
            "десинк-аудит: завершён (ход {}, юнитов {}, расхождений {})",
            turn,
            report.units,
            report.mismatches.len()
        );
        Ok(report)
    }
}
