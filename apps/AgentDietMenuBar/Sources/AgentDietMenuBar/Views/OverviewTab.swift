import SwiftUI

struct OverviewTab: View {
    @Bindable var state: AppState

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                if state.isAuditing && state.auditReport == nil {
                    VStack(spacing: 10) {
                        ProgressView()
                            .controlSize(.regular)
                        Text("Scanning Codex, Claude Code, Cursor & Git Worktrees...")
                            .font(.system(size: 12))
                            .foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 60)
                } else if let report = state.auditReport {
                    summaryCards(report)
                    bloatInsightBar
                    protectedSection(report)
                    safeSection(report)
                    worktreesSection(report)
                } else {
                    VStack(spacing: 8) {
                        Text("No scan data yet")
                            .font(.system(size: 13, weight: .medium))
                        Button("Run Session-Sacred Audit") {
                            Task { await state.refreshAudit() }
                        }
                        .buttonStyle(.borderedProminent)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 60)
                }
            }
            .padding(14)
        }
    }

    private func summaryCards(_ report: AuditReport) -> some View {
        HStack(spacing: 8) {
            metricTile(
                title: "Protected",
                value: formatBytes(report.totalProtectedBytes),
                subtitle: "Never deleted",
                color: .blue,
                icon: "lock.shield.fill"
            )
            metricTile(
                title: "Safe Cache",
                value: formatBytes(report.totalSafeBytes),
                subtitle: "Trashable",
                color: .green,
                icon: "trash.fill"
            )
            metricTile(
                title: "Review",
                value: formatBytes(report.totalReviewBytes),
                subtitle: "Human check",
                color: .orange,
                icon: "eye.fill"
            )
        }
    }

    private func metricTile(
        title: String,
        value: String,
        subtitle: String,
        color: Color,
        icon: String
    ) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 4) {
                Image(systemName: icon)
                    .font(.system(size: 10))
                    .foregroundStyle(color)
                Text(title)
                    .font(.system(size: 10.5, weight: .medium))
                    .foregroundStyle(.secondary)
            }
            Text(value)
                .font(.system(size: 15, weight: .bold).monospacedDigit())
                .contentTransition(.numericText())
            Text(subtitle)
                .font(.system(size: 9.5))
                .foregroundStyle(.tertiary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(Color.primary.opacity(0.04))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .stroke(color.opacity(0.22), lineWidth: 1)
                )
        )
    }

    private var bloatInsightBar: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("Where Session Bloat Actually Comes From")
                    .font(.system(size: 11, weight: .semibold))
                Spacer()
                Button("Go to Diet →") {
                    withAnimation(.snappy(duration: 0.18)) {
                        state.selectedTab = .diet
                    }
                }
                .buttonStyle(.plain)
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(.blue)
            }

            GeometryReader { geo in
                HStack(spacing: 2) {
                    RoundedRectangle(cornerRadius: 3)
                        .fill(Color.blue)
                        .frame(width: max(8, geo.size.width * 0.03))
                    RoundedRectangle(cornerRadius: 3)
                        .fill(Color.purple)
                        .frame(width: geo.size.width * 0.33)
                    RoundedRectangle(cornerRadius: 3)
                        .fill(
                            LinearGradient(
                                colors: [Color.orange, Color.pink],
                                startPoint: .leading,
                                endPoint: .trailing
                            )
                        )
                }
            }
            .frame(height: 8)

            HStack(spacing: 10) {
                legendDot(color: .blue, text: "1.1% Your Originals (Locked)")
                legendDot(color: .purple, text: "32.5% Dupes")
                legendDot(color: .orange, text: "66.4% Agent Shots")
            }
            .font(.system(size: 9.5))
            .foregroundStyle(.secondary)
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .fill(Color.primary.opacity(0.035))
        )
    }

    private func legendDot(color: Color, text: String) -> some View {
        HStack(spacing: 4) {
            Circle().fill(color).frame(width: 6, height: 6)
            Text(text)
        }
    }

    private func protectedSection(_ report: AuditReport) -> some View {
        let items = report.findings.filter { $0.tier == .protected }
        return VStack(alignment: .leading, spacing: 6) {
            sectionTitle("Session-Sacred Protected", count: items.count, color: .blue)
            ForEach(items) { f in
                HStack(alignment: .center, spacing: 8) {
                    Image(systemName: "lock.fill")
                        .font(.system(size: 10))
                        .foregroundStyle(.blue)
                        .frame(width: 16)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(f.label.replacingOccurrences(of: " (Session-Sacred)", with: ""))
                            .font(.system(size: 11.5, weight: .medium))
                            .lineLimit(1)
                        if let first = f.evidence.first {
                            Text(first)
                                .font(.system(size: 10))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                    Spacer()
                    Text(formatBytes(f.physicalBytes))
                        .font(.system(size: 11.5, weight: .semibold).monospacedDigit())
                        .contentTransition(.numericText())
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 7)
                .background(
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(Color.primary.opacity(0.03))
                )
            }
        }
    }

    private func safeSection(_ report: AuditReport) -> some View {
        let items = report.findings.filter { $0.tier == .safe && $0.action == .trashPath }
        return Group {
            if !items.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        sectionTitle("Safe Caches", count: items.count, color: .green)
                        Spacer()
                        Button {
                            Task { await state.trashSafeCaches() }
                        } label: {
                            Label("Trash Safe", systemImage: "trash")
                                .font(.system(size: 10.5, weight: .semibold))
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                    }
                    ForEach(items.prefix(4)) { f in
                        HStack {
                            Text(f.label)
                                .font(.system(size: 11))
                                .lineLimit(1)
                            Spacer()
                            Text(formatBytes(f.physicalBytes))
                                .font(.system(size: 11, weight: .medium).monospacedDigit())
                                .foregroundStyle(.green)
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(
                            RoundedRectangle(cornerRadius: 7, style: .continuous)
                                .fill(Color.green.opacity(0.06))
                        )
                    }
                }
            }
        }
    }

    private func worktreesSection(_ report: AuditReport) -> some View {
        Group {
            if !report.worktrees.isEmpty {
                let dirtyCount = report.worktrees.filter { $0.dirtyFiles > 0 }.count
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        sectionTitle("Git Worktrees", count: report.worktrees.count, color: .orange)
                        Spacer()
                        if dirtyCount > 0 {
                            Text("\(dirtyCount) Dirty Protected")
                                .font(.system(size: 10, weight: .semibold))
                                .foregroundStyle(.red)
                                .padding(.horizontal, 6)
                                .padding(.vertical, 2)
                                .background(Capsule().fill(Color.red.opacity(0.12)))
                        }
                    }
                    ForEach(report.worktrees.prefix(5)) { wt in
                        HStack(spacing: 8) {
                            Image(systemName: wt.dirtyFiles > 0 ? "exclamationmark.shield.fill" : "arrow.triangle.branch")
                                .font(.system(size: 11))
                                .foregroundStyle(wt.dirtyFiles > 0 ? .red : (wt.tier == .safe ? .green : .orange))
                            VStack(alignment: .leading, spacing: 1) {
                                Text(URL(fileURLWithPath: wt.worktreePath).lastPathComponent)
                                    .font(.system(size: 11, weight: .medium))
                                    .lineLimit(1)
                                Text(wt.dirtyFiles > 0 ? "DIRTY (\(wt.dirtyFiles) files) · \(wt.branch)" : wt.branch)
                                    .font(.system(size: 9.5))
                                    .foregroundStyle(wt.dirtyFiles > 0 ? .red : .secondary)
                                    .lineLimit(1)
                            }
                            Spacer()
                            Text(formatBytes(wt.physicalBytes))
                                .font(.system(size: 11, weight: .medium).monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                        .padding(.horizontal, 10)
                        .padding(.vertical, 6)
                        .background(
                            RoundedRectangle(cornerRadius: 8, style: .continuous)
                                .fill(Color.primary.opacity(0.03))
                        )
                    }
                }
            }
        }
    }

    private func sectionTitle(_ title: String, count: Int, color: Color) -> some View {
        HStack(spacing: 5) {
            Text(title.uppercased())
                .font(.system(size: 10, weight: .bold))
                .foregroundStyle(.secondary)
            Text("\(count)")
                .font(.system(size: 9.5, weight: .bold).monospacedDigit())
                .foregroundStyle(color)
                .padding(.horizontal, 5)
                .padding(.vertical, 1)
                .background(Capsule().fill(color.opacity(0.14)))
        }
    }
}
