import { CalendarRange, ChevronDown, X } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { Button } from '@/components/ui/button'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover'
import { DatePicker } from '@/components/date-picker'
import { cn } from '@/lib/utils'
import { formatYmd } from '@/lib/date'

type Props = {
  from: Date | undefined
  to: Date | undefined
  onChange: (from: Date | undefined, to: Date | undefined) => void
}

function daysAgo(days: number): Date {
  const d = new Date()
  d.setHours(0, 0, 0, 0)
  d.setDate(d.getDate() - days)
  return d
}

/** Compact date-range popover matching the attachment/mail time range filter. */
export function DocumentDateRangeFilter({ from, to, onChange }: Props) {
  const { t } = useTranslation()
  const label = () => {
    if (!from && !to) return t('documents.documentDate', 'Document date')
    if (from && to) return `${formatYmd(from)} → ${formatYmd(to)}`
    if (from) return `${t('time.since')} ${formatYmd(from)}`
    return `${t('time.before')} ${formatYmd(to!)}`
  }
  const active = Boolean(from || to)
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button
          size='sm'
          variant='outline'
          className={cn(
            'h-9 w-full justify-start gap-2 px-3 text-xs font-normal',
            active && 'bg-primary/10 text-primary hover:bg-primary/20'
          )}>
          <CalendarRange className='h-4 w-4 shrink-0' />
          <span className='truncate'>{label()}</span>
          <ChevronDown className='ms-auto h-3.5 w-3.5 shrink-0 opacity-60' />
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align='start'
        sideOffset={8}
        className='w-72 space-y-4 p-3'>
        <div className='space-y-2'>
          <div className='text-[11px] font-semibold uppercase tracking-wider text-muted-foreground'>
            {t('time.recent_range')}
          </div>
          <div className='flex flex-wrap gap-1.5'>
            {[7, 30, 90].map((d) => (
              <Button
                key={d}
                size='sm'
                variant='outline'
                className='h-7 px-2 text-xs font-normal'
                onClick={() => onChange(daysAgo(d), undefined)}>
                {t('time.last_days', { count: d })}
              </Button>
            ))}
            {[3, 6].map((m) => (
              <Button
                key={m}
                size='sm'
                variant='outline'
                className='h-7 px-2 text-xs font-normal'
                onClick={() => onChange(daysAgo(m * 30), undefined)}>
                {t('time.last_months', { count: m })}
              </Button>
            ))}
          </div>
        </div>
        <div className='space-y-2'>
          <div className='text-[11px] font-semibold uppercase tracking-wider text-muted-foreground'>
            {t('time.historical')}
          </div>
          <div className='flex flex-wrap gap-1.5'>
            {[1, 2, 3].map((y) => (
              <Button
                key={y}
                size='sm'
                variant='outline'
                className='h-7 px-2 text-xs font-normal'
                onClick={() => onChange(undefined, daysAgo(y * 365))}>
                {t('time.over_years_ago', {
                  count: y,
                  unit: y === 1 ? t('time.year') : t('time.years'),
                })}
              </Button>
            ))}
          </div>
        </div>
        <div className='space-y-2'>
          <div className='text-[11px] font-semibold uppercase tracking-wider text-muted-foreground'>
            {t('time.absolute_range')}
          </div>
          <div className='space-y-1.5'>
            <span className='text-[10px] font-medium uppercase text-muted-foreground'>
              {t('time.since')}
            </span>
            <DatePicker
              selected={from}
              onSelect={(date) => onChange(date, to)}
              placeholder={t('time.start_date')}
              className='h-8 w-full min-w-0 text-xs'
            />
          </div>
          <div className='space-y-1.5'>
            <span className='text-[10px] font-medium uppercase text-muted-foreground'>
              {t('time.before')}
            </span>
            <DatePicker
              selected={to}
              onSelect={(date) => onChange(from, date)}
              placeholder={t('time.end_date')}
              className='h-8 w-full min-w-0 text-xs'
            />
          </div>
        </div>
        {active && (
          <Button
            variant='ghost'
            size='sm'
            onClick={() => onChange(undefined, undefined)}
            className='h-7 w-full justify-start text-xs text-muted-foreground hover:bg-destructive/10 hover:text-destructive'>
            <X className='mr-2 h-3.5 w-3.5' />
            {t('time.clear_filters')}
          </Button>
        )}
      </PopoverContent>
    </Popover>
  )
}
