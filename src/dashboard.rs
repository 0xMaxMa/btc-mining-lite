use crate::{
    HISTORY_ROWS,
    explorer::{Candidate, Explorer},
    host::{Host, meter},
};
use chrono::Utc;
use console::{measure_text_width, style, truncate_str};
use std::collections::VecDeque;

#[derive(Clone)]
pub struct SyncProgress {
    pub blocks: u32,
    pub headers: u32,
    pub verified: f64,
    pub peers: usize,
    pub presync: i64,
}

impl SyncProgress {
    pub fn summary(&self) -> String {
        format!(
            "{:.3}% verified · {} blocks · {} headers · {} peers",
            self.verified, self.blocks, self.headers, self.peers
        )
    }
}

fn fit(line: &str, width: usize) -> String {
    let value = truncate_str(line, width, "…");
    format!(
        "{}{}",
        value,
        " ".repeat(width.saturating_sub(measure_text_width(&value)))
    )
}

fn card(title: &str, color: u8, width: usize, rows: usize, body: &[String]) -> Vec<String> {
    let label = format!("─ {title} ");
    let edge = |s: String| style(s).for_stderr().color256(color).to_string();
    let vertical = edge("│".into());
    let mut out = vec![edge(format!(
        "╭{label}{}╮",
        "─".repeat(width.saturating_sub(2 + measure_text_width(&label)))
    ))];
    for i in 0..rows {
        let line = body.get(i).map(String::as_str).unwrap_or("");
        out.push(format!(
            "{vertical} {} {vertical}",
            fit(line, width.saturating_sub(4))
        ));
    }
    out.push(edge(format!("╰{}╯", "─".repeat(width.saturating_sub(2)))));
    out
}

fn pair(left: Vec<String>, right: Vec<String>) -> Vec<String> {
    left.into_iter()
        .zip(right)
        .map(|(a, b)| format!("{a}  {b}"))
        .collect()
}

pub struct Dashboard<'a> {
    pub host: &'a Host,
    pub explorer: &'a Explorer,
    pub network: &'a str,
    pub state: &'a str,
    pub speed: &'a str,
    pub graph: &'a str,
    pub split: Option<&'a str>,
    pub gpu_status: &'a str,
    pub settings: &'a str,
    pub uptime: &'a str,
    pub accepted: u64,
    pub rejected: u64,
    pub work: Option<Candidate>,
    pub sync: Option<&'a SyncProgress>,
    pub activity: &'a VecDeque<String>,
}

impl Dashboard<'_> {
    pub fn frame(&self, cols: usize, rows: usize) -> String {
        let width = cols.saturating_sub(2).clamp(1, 168);
        let left = width.saturating_sub(2) / 2;
        let right = width.saturating_sub(left + 2);
        let badge = style(self.state)
            .for_stderr()
            .color256(if self.state == "MINING" { 82 } else { 221 })
            .bold();
        let title = format!(
            "{}   {}   ● {badge}",
            style("BTC MINING LITE").for_stderr().color256(87).bold(),
            self.network.to_uppercase()
        );
        let clock = Utc::now().format("%H:%M:%S UTC").to_string();
        let mut lines = vec![format!(
            "{}{}",
            fit(&title, width.saturating_sub(12)),
            style(clock).for_stderr().dim()
        )];
        let mut node = vec![format!("Mempool   {}", self.explorer.pool_line())];
        if let Some(sync) = self.sync {
            node.insert(
                0,
                format!(
                    "Verify    {} {:.3}%",
                    meter(sync.verified as f32, 10, false),
                    sync.verified
                ),
            );
            node.insert(
                1,
                format!(
                    "Chain     {} blocks / {} headers",
                    sync.blocks, sync.headers
                ),
            );
            if sync.presync > i64::from(sync.headers) {
                node.push(format!(
                    "Peers     {} · header pre-sync {}",
                    sync.peers, sync.presync
                ));
            } else {
                node.push(format!("Peers     {}", sync.peers));
            }
        } else {
            node.insert(0, format!("Network   {}", self.network));
        }
        let usage = self.explorer.usage.line();
        node.push(usage.clone());
        let candidate = match self.work {
            Some(c) => vec![
                format!("Height    #{}   ·   {} tx", c.height, c.txs),
                format!("Size      {:.2} kB", c.size as f64 / 1000.0),
                format!(
                    "Fees      {}",
                    c.fees
                        .map(|v| format!("{v} sat"))
                        .unwrap_or_else(|| "unavailable".into())
                ),
                format!("Payout    {:.8} BTC", c.reward as f64 / 1e8),
            ],
            None => vec![if self.state == "SYNCING" {
                "Waiting for node sync".into()
            } else {
                "Waiting for a block template".into()
            }],
        };
        let mut mining = vec![
            format!(
                "{}   {}",
                style(self.speed).for_stderr().color256(119).bold(),
                style(self.graph).for_stderr().color256(78)
            ),
            format!("Workers   {}", self.settings),
            format!("GPU {}", self.gpu_status),
            format!(
                "Blocks    {} accepted · {} rejected",
                self.accepted, self.rejected
            ),
            format!("Uptime    {}", self.uptime),
        ];
        if let Some(split) = self.split {
            mining.push(split.to_owned());
        }
        let recent: Vec<_> = self
            .explorer
            .recent_lines()
            .lines()
            .map(str::to_owned)
            .collect();
        let events: Vec<_> = self.activity.iter().cloned().collect();
        let paired_history = width >= 70 && rows < 27;
        let history_height = (HISTORY_ROWS + 2) * if paired_history { 1 } else { 2 };
        let upper_height = rows.saturating_sub(1 + history_height);
        if width < 70 || upper_height < 4 + mining.len() + node.len().max(candidate.len()) {
            // Short terminals retain every category, with compact rows in each panel.
            let host_width = if width >= 70 { left } else { width };
            let mut host = self.host.panel(host_width.saturating_sub(4), 3);
            host.extend([
                format!("Miner GPU {}", self.gpu_status),
                format!("{} · {} · {}", self.speed, self.settings, self.uptime),
                format!(
                    "Blocks    {} accepted · {} rejected",
                    self.accepted, self.rejected
                ),
            ]);
            if let Some(split) = self.split {
                host.push(split.to_owned());
            }
            let compact = vec![
                self.sync
                    .map(SyncProgress::summary)
                    .unwrap_or_else(|| self.state.into()),
                self.work
                    .map(|c| c.summary())
                    .unwrap_or_else(|| candidate[0].clone()),
                usage,
                format!("Mempool   {}", self.explorer.pool_line()),
            ];
            if width >= 70 {
                lines.extend(pair(
                    card("SYSTEM / MINER", 73, left, host.len(), &host),
                    card("NODE / CANDIDATE", 111, right, host.len(), &compact),
                ));
            } else if upper_height >= host.len() + 8 {
                lines.extend(card("SYSTEM / MINER", 73, width, host.len(), &host));
                lines.extend(card("NODE / CANDIDATE", 111, width, 4, &compact));
            } else {
                lines.extend(host.into_iter().chain(compact).take(upper_height));
            }
        } else {
            let gaps = usize::from(rows >= 30) * 2;
            let mid_rows = node.len().max(candidate.len());
            let host_rows = upper_height.saturating_sub(mid_rows + 4 + gaps).clamp(4, 9);
            let host = self.host.panel(left.saturating_sub(4), host_rows);
            let top_rows = host.len().max(mining.len());
            lines.extend(pair(
                card(
                    &format!("SYSTEM · {}", self.host.scope()),
                    73,
                    left,
                    top_rows,
                    &host,
                ),
                card("SOLO MINER", 78, right, top_rows, &mining),
            ));
            if rows >= 30 {
                lines.push(String::new());
            }
            lines.extend(pair(
                card("BITCOIN CORE", 111, left, mid_rows, &node),
                card("CANDIDATE BLOCK", 215, right, mid_rows, &candidate),
            ));
            if rows >= 30 {
                lines.push(String::new());
            }
        }
        if paired_history {
            lines.extend(pair(
                card("RECENT BLOCKS", 141, left, HISTORY_ROWS, &recent),
                card("ACTIVITY · UTC", 109, right, HISTORY_ROWS, &events),
            ));
        } else {
            let title = if width >= 70 {
                "RECENT BLOCKS · TX / MEDIAN RATE / FEES / AGE"
            } else {
                "RECENT BLOCKS"
            };
            lines.extend(card(title, 141, width, HISTORY_ROWS, &recent));
            lines.extend(card("ACTIVITY · UTC", 109, width, HISTORY_ROWS, &events));
        }
        let margin = " ".repeat(cols.saturating_sub(width) / 2);
        lines
            .into_iter()
            .take(rows)
            .map(|l| format!("{margin}{}", truncate_str(&l, width, "…")))
            .collect::<Vec<_>>()
            .join("\x1b[K\r\n")
    }
}
