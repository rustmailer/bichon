//
// Copyright (c) 2025-2026 rustmailer.com[](https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//

import type { ReactNode } from 'react';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { Skeleton } from '@/components/ui/skeleton';
import { XAxis, YAxis, CartesianGrid, Tooltip, ResponsiveContainer, BarChart, Bar } from 'recharts';
import {
  Database,
  Inbox,
  LayoutDashboard,
  Mail,
  Paperclip,
  Users,
  type LucideIcon,
} from 'lucide-react';
import { cn, formatBytes, formatNumber } from '@/lib/utils';
import { useQuery } from '@tanstack/react-query';
import { get_dashboard_stats, Group, INITIAL_DASHBOARD_STATS, TimeBucket } from '@/api/system/api';
import { MinimalAccount } from '@/api/account/api';
import { Main } from '@/components/layout/main';
import { FixedHeader } from '@/components/layout/fixed-header';
import { useTranslation } from 'react-i18next';
import { getToken } from '@/stores/authStore';
import { useNavigate } from '@tanstack/react-router';
import useMinimalAccountList from '@/hooks/use-minimal-account-list';
import { editionBrandName, useEdition } from '@/hooks/use-edition';
import {
  Tooltip as TooltipUI,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from '@/components/ui/tooltip';

interface DailyActivity {
  date: string;
  fullDate: string;
  count: number;
  timestamp_ms: number;
}

type QuickSearchParams = {
  pageSize?: number;
  sortOrder?: 'asc' | 'desc';
};

const prefersReducedMotion =
  typeof window !== 'undefined' &&
  typeof window.matchMedia === 'function' &&
  window.matchMedia('(prefers-reduced-motion: reduce)').matches;

const CARD_CLASS = 'rounded-xl border shadow-none';

function convertRecentActivity(timeBuckets: TimeBucket[], locale: string): DailyActivity[] {
  const shortFormatter = new Intl.DateTimeFormat(locale, {
    month: 'short',
    day: 'numeric',
  });
  const fullFormatter = new Intl.DateTimeFormat(locale, {
    year: 'numeric',
    month: 'long',
    day: 'numeric',
  });

  return timeBuckets.map(bucket => {
    const date = new Date(bucket.timestamp_ms);
    return {
      date: shortFormatter.format(date),
      fullDate: fullFormatter.format(date),
      count: bucket.count,
      timestamp_ms: bucket.timestamp_ms,
    };
  });
}

const MetricCellSkeleton = () => (
  <div className="space-y-2.5 bg-card p-5">
    <Skeleton className="h-4 w-24" />
    <Skeleton className="h-7 w-28" />
    <Skeleton className="h-3 w-20" />
  </div>
);

function StatCell({
  label,
  value,
  hint,
  icon: Icon,
}: {
  label: string;
  value: string;
  hint: ReactNode;
  icon: LucideIcon;
}) {
  return (
    <div className="flex flex-col bg-card p-5">
      <div className="flex items-start justify-between gap-3">
        <p className="text-sm font-medium text-muted-foreground">{label}</p>
        <Icon className="h-4 w-4 shrink-0 text-primary" aria-hidden="true" />
      </div>
      <p className="mt-2 text-[28px] font-semibold leading-none tracking-tight text-foreground">
        {value}
      </p>
      <p className="mt-2 text-xs leading-relaxed text-muted-foreground">{hint}</p>
    </div>
  );
}

function LegendRow({
  swatch,
  label,
  value,
}: {
  swatch: string;
  label: string;
  value: string;
}) {
  return (
    <div className="flex items-center justify-between gap-3">
      <dt className="flex min-w-0 items-center gap-2 text-muted-foreground">
        <span className={cn('h-1.5 w-4 shrink-0 rounded-full', swatch)} aria-hidden="true" />
        <span className="truncate">{label}</span>
      </dt>
      <dd className="shrink-0 font-medium tabular-nums text-foreground">{value}</dd>
    </div>
  );
}

interface TopListRow {
  id: string;
  label: string;
  tooltip?: string;
  value: string;
  weight: number;
  onSelect: () => void;
}

function TopListCard({
  title,
  rows,
  emptyText,
}: {
  title: string;
  rows: TopListRow[];
  emptyText: string;
}) {
  const maxWeight = Math.max(...rows.map(row => row.weight), 1);

  return (
    <Card className={cn(CARD_CLASS, 'flex flex-col')}>
      <CardHeader className="border-b border-border/60 px-5 py-3.5">
        <CardTitle className="text-sm font-semibold">{title}</CardTitle>
      </CardHeader>
      <CardContent className="p-0">
        {rows.length > 0 ? (
          <ul className="p-2">
            {rows.map((row, index) => {
              const barPercent =
                row.weight > 0 ? Math.max(4, Math.min(100, (row.weight / maxWeight) * 100)) : 0;
              return (
                <li key={row.id}>
                  <TooltipUI>
                    <TooltipTrigger asChild>
                      <button
                        type="button"
                        onClick={row.onSelect}
                        className="group flex w-full items-center gap-3 rounded-lg px-2 py-2 text-left outline-none transition-colors duration-150 hover:bg-accent/60 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-card motion-reduce:transition-none"
                      >
                        <span className="w-4 shrink-0 text-right text-xs tabular-nums text-muted-foreground">
                          {index + 1}
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className="block truncate text-sm font-medium text-foreground/90 transition-colors group-hover:text-foreground group-hover:underline group-hover:decoration-foreground/30 group-hover:underline-offset-2 motion-reduce:transition-none">
                            {row.label}
                          </span>
                          <span className="mt-1.5 block h-1 w-full overflow-hidden rounded-full bg-muted">
                            <span
                              className="block h-full rounded-full bg-primary/80"
                              style={{ width: `${barPercent}%` }}
                            />
                          </span>
                        </span>
                        <span className="shrink-0 text-xs font-medium tabular-nums text-foreground">
                          {row.value}
                        </span>
                      </button>
                    </TooltipTrigger>
                    <TooltipContent side="top" className="max-w-md break-all">
                      {row.tooltip || row.label}
                    </TooltipContent>
                  </TooltipUI>
                </li>
              );
            })}
          </ul>
        ) : (
          <div className="flex flex-col items-center justify-center px-4 py-10 text-center text-muted-foreground">
            <Inbox className="mb-2 h-8 w-8 opacity-40" aria-hidden="true" />
            <p className="text-xs font-medium">{emptyText}</p>
          </div>
        )}
      </CardContent>
    </Card>
  );
}

export default function MailArchiveDashboard() {
  const token = getToken();
  const { data: stats, isLoading } = useQuery({
    queryKey: ['dashboard-stats'],
    enabled: !!token,
    queryFn: get_dashboard_stats,
    placeholderData: INITIAL_DASHBOARD_STATS,
  });

  const navigate = useNavigate();
  const { t, i18n } = useTranslation();
  const currentLocale = i18n.resolvedLanguage || i18n.language || navigator.language;

  const stats1 = stats ?? INITIAL_DASHBOARD_STATS;
  const { edition, isDesktop } = useEdition();
  const brandName = editionBrandName(edition);
  const releaseRepo =
    edition !== 'community' || isDesktop
      ? 'rustmailer/bichon-pro-release'
      : 'rustmailer/bichon';
  const currentYear = new Date().getFullYear();
  const copyrightYears = currentYear > 2025 ? `2025–${currentYear}` : '2025';

  // Filesystem usage cannot be attributed per account. A restricted caller
  // gets scoped email counts but no physical storage figures; the backend
  // sends `storage_stats_available: false` (old servers omit it, which we
  // must keep treating as available).
  const storageAvailable = stats1.storage_stats_available !== false;
  const logicalSize = stats1.total_size_bytes ?? 0;
  // Compression ratio is about email data only. The search indexes are shown
  // for information but deliberately excluded from the ratio.
  const emailDataSize = storageAvailable ? stats1.storage_usage_bytes ?? 0 : 0;
  const indexSize = storageAvailable ? stats1.index_usage_bytes ?? 0 : 0;
  const savedBytes = storageAvailable ? Math.max(0, logicalSize - emailDataSize) : 0;

  const savingsPercent =
    storageAvailable && logicalSize > 0
      ? Math.max(0, (1 - emailDataSize / logicalSize) * 100).toFixed(1)
      : null;

  // Scale by the larger of the two so the bar never overflows when the stored
  // data exceeds the original size. The empty part is the saved space.
  const barScale = Math.max(logicalSize, emailDataSize, 1);
  const storedWidth = storageAvailable && logicalSize > 0 ? (emailDataSize / barScale) * 100 : 0;
  const savedWidth = storageAvailable && logicalSize > 0 ? (savedBytes / barScale) * 100 : 0;

  const withAttachmentCount = stats1.with_attachment_count ?? 0;
  const withoutAttachmentCount = stats1.without_attachment_count ?? 0;
  const totalAttachments = withAttachmentCount + withoutAttachmentCount;
  const attachmentRatio = totalAttachments > 0 ? withAttachmentCount / totalAttachments : 0;
  const withAttachmentPercent = attachmentRatio * 100;

  const activity = stats1.recent_activity?.length
    ? convertRecentActivity(stats1.recent_activity, currentLocale)
    : [];
  const hasRecentActivity = activity.length > 0;
  const activityTotal = activity.reduce((sum, bucket) => sum + bucket.count, 0);

  const { minimalList } = useMinimalAccountList();
  // Resolve the account a top_accounts row refers to. The row key is the
  // account email, which is NOT unique across accounts (e.g. a NoSync
  // import and an IMAP account for the same mailbox) — look it up by
  // account_id when the backend provides one, and only fall back to the
  // email (older backend / mock data) when it doesn't.
  const resolveTopAccount = (acc: Group): MinimalAccount | null => {
    if (!minimalList) return null;
    if (acc.account_id != null) {
      return minimalList.find(a => a.id === acc.account_id) ?? null;
    }
    return minimalList.find(a => a.email === acc.key) ?? null;
  };

  const handleQuickSearch = (filter: Record<string, unknown>) => {
    navigate({
      to: '/search',
      search: (prev: QuickSearchParams) => ({
        page: 1,
        pageSize: prev.pageSize ?? 50,
        // Leave sortBy unset: the backend defaults to RELEVANCE when the
        // query has a text term, DATE otherwise.
        sortOrder: prev.sortOrder ?? 'desc',
        q: JSON.stringify(filter),
      }),
    });
  };

  const handleQuickAttachmentSearch = (filter: Record<string, unknown>) => {
    navigate({
      to: '/attachment',
      search: (prev: QuickSearchParams) => ({
        page: 1,
        pageSize: prev.pageSize ?? 50,
        // Leave sortBy unset: the backend defaults to RELEVANCE when the
        // query has a text term, DATE otherwise.
        sortOrder: prev.sortOrder ?? 'desc',
        q: JSON.stringify(filter),
      }),
    });
  };

  const senderRows: TopListRow[] = (stats1.top_senders ?? []).slice(0, 10).map((s, i) => ({
    id: `${s.key}-${i}`,
    label: s.key,
    tooltip: s.key,
    value: formatNumber(s.count),
    weight: s.count,
    onSelect: () => handleQuickSearch({ from: s.key }),
  }));

  const largeEmailRows: TopListRow[] = (stats1.top_largest_emails ?? []).slice(0, 10).map((m, i) => {
    const subject = m.subject || t('dashboard.noSubject');
    return {
      id: `${m.id}-${i}`,
      label: subject,
      tooltip: subject,
      value: formatBytes(m.size_bytes),
      weight: m.size_bytes,
      onSelect: () => handleQuickSearch({ id: m.id }),
    };
  });

  const largeAttachmentRows: TopListRow[] = (stats1.top_largest_attachments ?? [])
    .slice(0, 10)
    .map((a, i) => {
      const name = a.name || 'Unnamed';
      return {
        id: `${a.id}-${i}`,
        label: name,
        tooltip: name,
        value: formatBytes(a.size_bytes),
        weight: a.size_bytes,
        onSelect: () => handleQuickAttachmentSearch({ id: a.id }),
      };
    });

  const topAccountRows: TopListRow[] = (stats1.top_accounts ?? []).slice(0, 10).map((acc, i) => {
    const account = resolveTopAccount(acc);
    return {
      id: `${acc.account_id ?? acc.key}-${i}`,
      label: account?.name || acc.key,
      tooltip: acc.key,
      value: formatNumber(acc.count),
      weight: acc.count,
      onSelect: () => handleQuickSearch({ account_ids: [account?.id || 0] }),
    };
  });

  if (isLoading) {
    return (
      <>
        <FixedHeader />
        <Main>
          <div className="mx-auto flex w-full max-w-[1400px] flex-col gap-5 px-4 pb-8">
            <Skeleton className="h-8 w-40" />
            <div className="grid grid-cols-1 gap-px overflow-hidden rounded-xl border bg-border sm:grid-cols-2 xl:grid-cols-4">
              {[...Array(4)].map((_, i) => (
                <MetricCellSkeleton key={i} />
              ))}
            </div>
            <div className="grid grid-cols-1 gap-4 lg:grid-cols-2 xl:grid-cols-12">
              <Skeleton className="h-[300px] rounded-xl lg:col-span-2 xl:col-span-6" />
              <Skeleton className="h-[300px] rounded-xl xl:col-span-3" />
              <Skeleton className="h-[300px] rounded-xl xl:col-span-3" />
            </div>
            <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-4">
              {[...Array(4)].map((_, i) => (
                <Skeleton key={i} className="h-[440px] rounded-xl" />
              ))}
            </div>
          </div>
        </Main>
      </>
    );
  }

  return (
    <TooltipProvider delayDuration={200}>
      <FixedHeader />
      <Main>
        <div className="mx-auto flex w-full max-w-[1400px] flex-col gap-5 px-4 pb-8">
          {/* Page title */}
          <div className="flex items-center gap-2.5">
            <span className="flex h-8 w-8 items-center justify-center rounded-lg border bg-card text-primary">
              <LayoutDashboard className="h-4 w-4" aria-hidden="true" />
            </span>
            <h1 className="text-xl font-semibold tracking-tight">{t('dashboard.title')}</h1>
          </div>

          {/* KPI band */}
          <div className="grid grid-cols-1 gap-px overflow-hidden rounded-xl border bg-border sm:grid-cols-2 xl:grid-cols-4">
            <StatCell
              label={t('dashboard.mailAccounts')}
              value={formatNumber(stats1.account_count)}
              hint={t('dashboard.connected')}
              icon={Users}
            />
            <StatCell
              label={t('dashboard.totalEmails')}
              value={formatNumber(stats1.email_count)}
              hint={t('dashboard.syncedLocally')}
              icon={Mail}
            />
            <StatCell
              label={t('dashboard.totalAttachments')}
              value={formatNumber(stats1.attachment_count)}
              hint={t('dashboard.regularAttachments')}
              icon={Paperclip}
            />
            <StatCell
              label={t('dashboard.totalEmailSize')}
              value={formatBytes(logicalSize)}
              hint={
                <>
                  {t('dashboard.actualDiskUsage')}
                  {': '}
                  {storageAvailable ? formatBytes(emailDataSize) : '—'}
                </>
              }
              icon={Database}
            />
          </div>

          {/* Analytics row */}
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-2 xl:grid-cols-12">
            <Card className={cn(CARD_CLASS, 'flex flex-col lg:col-span-2 xl:col-span-6')}>
              <CardHeader className="space-y-1 px-5 pb-3 pt-4">
                <CardTitle className="text-sm font-semibold">{t('dashboard.newEmails')}</CardTitle>
                <CardDescription className="text-xs">{t('dashboard.dayTrend')}</CardDescription>
              </CardHeader>
              <CardContent className="px-5 pb-5 pt-0">
                {hasRecentActivity ? (
                  <>
                    <div
                      className="h-[220px] w-full"
                      role="img"
                      aria-label={`${t('dashboard.newEmails')} — ${t('dashboard.dayTrend')}: ${formatNumber(activityTotal)} ${t('dashboard.emails')}`}
                    >
                      <ResponsiveContainer width="100%" height="100%">
                        <BarChart data={activity} margin={{ top: 8, right: 4, left: 0, bottom: 0 }}>
                          <defs>
                            <linearGradient
                              id="dashboard-activity-bar"
                              x1="0"
                              y1="0"
                              x2="0"
                              y2="1"
                            >
                              <stop
                                offset="0%"
                                stopColor="hsl(var(--primary))"
                                stopOpacity={1}
                              />
                              <stop
                                offset="100%"
                                stopColor="hsl(var(--primary))"
                                stopOpacity={0.7}
                              />
                            </linearGradient>
                          </defs>
                          <CartesianGrid
                            vertical={false}
                            stroke="hsl(var(--border))"
                            strokeOpacity={0.7}
                          />
                          <XAxis
                            dataKey="date"
                            tick={{ fontSize: 12, fill: 'hsl(var(--muted-foreground))' }}
                            tickLine={false}
                            axisLine={{ stroke: 'hsl(var(--border))' }}
                            tickMargin={10}
                            interval="preserveStartEnd"
                            minTickGap={28}
                          />
                          <YAxis
                            tick={{ fontSize: 12, fill: 'hsl(var(--muted-foreground))' }}
                            tickLine={false}
                            axisLine={false}
                            allowDecimals={false}
                            tickCount={4}
                            width={44}
                            tickFormatter={(v) => formatNumber(v as number)}
                          />
                          <Tooltip
                            cursor={{ fill: 'hsl(var(--muted))' }}
                            content={({ active, payload }) => {
                              if (!active || !payload?.length) return null;
                              const point = payload[0].payload as DailyActivity;
                              return (
                                <div className="rounded-lg border bg-popover px-3 py-2 text-popover-foreground shadow-sm">
                                  <p className="text-xs font-medium">{point.fullDate}</p>
                                  <p className="mt-1 flex items-center gap-1.5 text-xs text-muted-foreground">
                                    <span
                                      className="h-1.5 w-3 rounded-full bg-primary"
                                      aria-hidden="true"
                                    />
                                    {t('dashboard.emails')}:{' '}
                                    <span className="font-semibold tabular-nums text-foreground">
                                      {formatNumber(point.count)}
                                    </span>
                                  </p>
                                </div>
                              );
                            }}
                          />
                          <Bar
                            dataKey="count"
                            fill="url(#dashboard-activity-bar)"
                            radius={[4, 4, 0, 0]}
                            maxBarSize={20}
                            isAnimationActive={!prefersReducedMotion}
                          />
                        </BarChart>
                      </ResponsiveContainer>
                    </div>
                    <table className="sr-only">
                      <caption>{t('dashboard.newEmails')}</caption>
                      <thead>
                        <tr>
                          <th scope="col">{t('dashboard.dayTrend')}</th>
                          <th scope="col">{t('dashboard.emails')}</th>
                        </tr>
                      </thead>
                      <tbody>
                        {activity.map(bucket => (
                          <tr key={bucket.timestamp_ms}>
                            <td>{bucket.fullDate}</td>
                            <td>{formatNumber(bucket.count)}</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </>
                ) : (
                  <div className="flex h-[220px] flex-col items-center justify-center text-center text-muted-foreground">
                    <Inbox className="mb-2 h-10 w-10 opacity-40" aria-hidden="true" />
                    <p className="text-xs font-medium">{t('dashboard.noRecentActivity')}</p>
                  </div>
                )}
              </CardContent>
            </Card>

            <Card className={cn(CARD_CLASS, 'flex flex-col xl:col-span-3')}>
              <CardHeader className="px-5 pb-3 pt-4">
                <CardTitle className="text-sm font-semibold">{t('dashboard.efficiency')}</CardTitle>
              </CardHeader>
              <CardContent className="flex flex-1 flex-col gap-5 px-5 pb-5 pt-0">
                <div className="space-y-3">
                  <div className="flex items-baseline gap-2">
                    <span className="text-3xl font-semibold leading-none tracking-tight text-foreground">
                      {savingsPercent === null ? '—' : `${savingsPercent}%`}
                    </span>
                    <span className="text-xs font-medium text-muted-foreground">
                      {t('dashboard.saved')}
                    </span>
                  </div>
                  {storedWidth > 0 || savedWidth > 0 ? (
                    <div
                      className="flex h-2 w-full gap-[2px]"
                      role="img"
                      aria-label={`${t('dashboard.dataStorage')}: ${formatBytes(emailDataSize)}, ${t('dashboard.logicalVolume')}: ${formatBytes(logicalSize)}`}
                    >
                      {storedWidth > 0 && (
                        <div
                          className="h-full rounded-full bg-primary"
                          style={{ width: `${storedWidth}%` }}
                        />
                      )}
                      {savedWidth > 0 && (
                        <div className="h-full flex-1 rounded-full bg-muted-foreground/20" />
                      )}
                    </div>
                  ) : (
                    <div className="h-2 w-full rounded-full bg-muted" />
                  )}
                </div>

                <dl className="mt-auto space-y-2.5 text-xs">
                  <LegendRow
                    swatch="bg-primary"
                    label={t('dashboard.dataStorage')}
                    value={storageAvailable ? formatBytes(emailDataSize) : '—'}
                  />
                  <LegendRow
                    swatch="bg-primary/50"
                    label={t('dashboard.indexSize')}
                    value={storageAvailable ? formatBytes(indexSize) : '—'}
                  />
                  <LegendRow
                    swatch="bg-muted-foreground/40"
                    label={t('dashboard.logicalVolume')}
                    value={formatBytes(logicalSize)}
                  />
                </dl>

                <p className="border-t border-border/60 pt-3 text-xs leading-relaxed text-muted-foreground">
                  {storageAvailable ? (
                    <>
                      {t('dashboard.indexSize')}: {t('dashboard.indexNotInRatio')}
                    </>
                  ) : (
                    t(
                      'dashboard.storageAdminOnly',
                      'Storage and compression figures are only available to administrators.'
                    )
                  )}
                </p>
              </CardContent>
            </Card>

            <Card className={cn(CARD_CLASS, 'flex flex-col xl:col-span-3')}>
              <CardHeader className="px-5 pb-3 pt-4">
                <CardTitle className="text-sm font-semibold">
                  {t('dashboard.attachmentRatio')}
                </CardTitle>
              </CardHeader>
              <CardContent className="flex flex-1 flex-col gap-5 px-5 pb-5 pt-0">
                {totalAttachments > 0 ? (
                  <>
                    <div className="space-y-3">
                      <div className="flex items-baseline gap-2">
                        <span className="text-3xl font-semibold leading-none tracking-tight text-foreground">
                          {withAttachmentPercent.toFixed(1)}%
                        </span>
                        <span className="text-xs font-medium text-muted-foreground">
                          {t('dashboard.withAttachments')}
                        </span>
                      </div>
                      <div
                        className="flex h-2 w-full gap-[2px]"
                        role="img"
                        aria-label={t('dashboard.attachmentRatioDesc', {
                          percent: withAttachmentPercent.toFixed(1),
                        })}
                      >
                        {withAttachmentPercent > 0 && (
                          <div
                            className="h-full rounded-full bg-primary"
                            style={{ width: `${withAttachmentPercent}%` }}
                          />
                        )}
                        {withAttachmentPercent < 100 && (
                          <div className="h-full flex-1 rounded-full bg-muted-foreground/20" />
                        )}
                      </div>
                    </div>

                    <dl className="mt-auto space-y-2.5 text-xs">
                      <LegendRow
                        swatch="bg-primary"
                        label={t('dashboard.withAttachments')}
                        value={formatNumber(withAttachmentCount)}
                      />
                      <LegendRow
                        swatch="bg-muted-foreground/40"
                        label={t('dashboard.noAttachments')}
                        value={formatNumber(withoutAttachmentCount)}
                      />
                    </dl>
                  </>
                ) : (
                  <div className="flex flex-1 flex-col items-center justify-center gap-2 py-8 text-center text-muted-foreground">
                    <Inbox className="h-10 w-10 opacity-40" aria-hidden="true" />
                    <p className="text-xs font-medium">{t('dashboard.noEmailsSynced')}</p>
                  </div>
                )}
              </CardContent>
            </Card>
          </div>

          {/* Top lists */}
          <div className="grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-4">
            <TopListCard
              title={t('dashboard.top10Senders')}
              rows={senderRows}
              emptyText={t('dashboard.noSendersData')}
            />
            <TopListCard
              title={t('dashboard.top10LargestEmails')}
              rows={largeEmailRows}
              emptyText={t('dashboard.noLargeEmails')}
            />
            <TopListCard
              title={t('dashboard.top10LargestAttachments')}
              rows={largeAttachmentRows}
              emptyText={t('dashboard.noAttachments')}
            />
            <TopListCard
              title={t('dashboard.top10Accounts')}
              rows={topAccountRows}
              emptyText={t('dashboard.noAccountData')}
            />
          </div>
        </div>
      </Main>

      <footer className="mt-auto shrink-0 border-t">
        <div className="mx-auto flex w-full max-w-[1400px] flex-wrap items-center justify-between gap-2 px-4 py-3 text-xs text-muted-foreground">
          <p>
            © {copyrightYears}{' '}
            <a
              href="https://bichon.rustmailer.com"
              target="_blank"
              rel="noopener noreferrer"
              className="font-medium text-foreground/80 hover:text-foreground hover:underline"
            >
              {brandName}
            </a>
          </p>
          {stats1.system_version && (
            <a
              href={`https://github.com/${releaseRepo}/releases/tag/${stats1.system_version}`}
              target="_blank"
              rel="noopener noreferrer"
              className="text-muted-foreground hover:text-foreground hover:underline"
            >
              v{stats1.system_version}
            </a>
          )}
        </div>
      </footer>
    </TooltipProvider>
  );
}
