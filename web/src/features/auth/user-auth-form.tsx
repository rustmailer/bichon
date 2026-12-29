//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.


import {
  HTMLAttributes,
  forwardRef,
  useEffect,
  useState,
  type ComponentProps,
  type ReactNode,
} from 'react'
import { useForm } from 'react-hook-form'
import { zodResolver } from '@hookform/resolvers/zod'
import { cn } from '@/lib/utils'
import { getFormSchema, type LoginFormValues } from './schema'
import {
  Form,
  FormControl,
  FormField,
  FormItem,
  FormLabel,
  FormMessage,
} from '@/components/ui/form'
import { Input } from '@/components/ui/input'
import { PasswordInput } from '@/components/password-input'
import { OtpInput } from '@/components/otp-input'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { setToken } from '@/stores/authStore'
import { clearSessionState } from '@/lib/session'
import { errorMessage, isTooManyRequests, retryAfterSeconds } from '@/lib/error'
import { rememberNavLayout } from '@/context/nav-layout-context'
import { toast } from '@/hooks/use-toast'
import { AxiosError } from 'axios'
import { ToastAction } from '@/components/ui/toast'
import { useNavigate } from '@tanstack/react-router'
import { Button } from '@/components/button'
import { useTranslation } from 'react-i18next'
import i18n from '@/i18n'

/** Plain-language text for the OIDC error codes the server redirects with.
 *  Unknown codes fall back to showing the raw code. */
const OIDC_ERROR_KEYS: Record<string, string> = {
  license_required: 'auth.ssoErrLicense',
  email_domain_not_allowed: 'auth.ssoErrDomain',
  discovery_invalid_issuer: 'settings.sso.errInvalidIssuer',
  discovery_dns: 'settings.sso.errDns',
  discovery_connection_refused: 'settings.sso.errRefused',
  discovery_timeout: 'settings.sso.errTimeout',
  discovery_tls: 'settings.sso.errTls',
  discovery_invalid_ca: 'settings.sso.errInvalidCa',
  discovery_network: 'settings.sso.errNetwork',
  discovery_redirect: 'settings.sso.errRedirect',
  discovery_not_found: 'settings.sso.errNotFound',
  discovery_access_denied: 'settings.sso.errAccessDenied',
  discovery_server_error: 'settings.sso.errServerError',
  discovery_http_error: 'settings.sso.errServerError',
  discovery_not_json: 'settings.sso.errNotJson',
  discovery_incomplete: 'settings.sso.errIncomplete',
  discovery_issuer_mismatch: 'settings.sso.errIssuerMismatch',
}
import { KeyRound, Loader2, Lock, LogIn, Shield, User } from 'lucide-react'
import { ldapLogin, login, mfaVerify, type LoginResult } from '@/api/users/api'
import { resolveApiUrl } from '@/api/branding/api'
import { get_sso_status } from '@/api/sso/api'
import { useTheme } from '@/context/theme-context'
import { isTheme } from '@/lib/theme'
import { useEdition } from '@/hooks/use-edition'

type UserAuthFormProps = HTMLAttributes<HTMLDivElement> & {
  /** Called instead of granting a session when the server demands a password
   *  change (built-in administrator still on the default password). */
  onMustChangePassword?: (ticket: string) => void
}

/** Input with a leading icon; the ref goes to the input so FormControl can
 *  still wire the label and the field. */
const IconField = forwardRef<
  HTMLInputElement,
  ComponentProps<typeof Input> & { icon: ReactNode }
>(({ icon, className, ...props }, ref) => (
  <div className='relative'>
    <span className='pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground'>
      {icon}
    </span>
    <Input ref={ref} className={cn('pl-9', className)} {...props} />
  </div>
))
IconField.displayName = 'IconField'

/** The password input already owns a ref for react-hook-form; the lock icon
 *  sits above its wrapper and the inner input gets the left padding. */
const PasswordField = forwardRef<
  HTMLInputElement,
  ComponentProps<typeof PasswordInput>
>(({ className, ...props }, ref) => (
  <div className='relative'>
    <Lock
      size={16}
      className='pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground'
    />
    <PasswordInput
      ref={ref}
      className={cn('[&_input]:pl-9', className)}
      {...props}
    />
  </div>
))
PasswordField.displayName = 'PasswordField'

export function UserAuthForm({
  className,
  onMustChangePassword,
  ...props
}: UserAuthFormProps) {
  const [isLoading, setIsLoading] = useState(false)
  const [mfaChallenge, setMfaChallenge] = useState<string | null>(null)
  const { setTheme } = useTheme();
  const queryClient = useQueryClient()
  const navigate = useNavigate()
  const { t } = useTranslation()

  const { isPro, ssoEnabled, ldapEnabled } = useEdition()

  // Ask whether the configured provider is actually reachable. A down IdP
  // used to be visible only in the server log: the page offered the button
  // and sent the user to a raw error page. The server caches the probe, so
  // this is one cheap request per page load.
  const { data: ssoStatus } = useQuery({
    queryKey: ['sso-status'],
    queryFn: get_sso_status,
    enabled: ssoEnabled,
    staleTime: 30_000,
    retry: 0,
  })
  const ssoUnavailable = ssoStatus !== undefined && !ssoStatus.available

  // The OIDC callback redirects back here with ?oidc_error=<code>. Surface it
  // once and strip it from the URL so a refresh does not repeat the toast.
  useEffect(() => {
    const params = new URLSearchParams(window.location.search)
    const code = params.get('oidc_error')
    if (!code) return
    const friendly = OIDC_ERROR_KEYS[code]
    toast({
      variant: 'destructive',
      title: t('auth.ssoFailed', 'Single sign-on failed'),
      description: friendly
        ? t(friendly, { status: '-' })
        : t(
            'auth.ssoFailedDesc',
            'The identity provider returned: {{code}}',
            { code },
          ),
    })
    params.delete('oidc_error')
    const query = params.toString()
    window.history.replaceState(
      null,
      '',
      `${window.location.pathname}${query ? `?${query}` : ''}${window.location.hash}`,
    )
  }, [t])

  // The OIDC callback redirects back here with ?mfa_challenge=<one-time token>
  // when the signed-in user has TOTP enabled. Move it into state and strip the
  // URL so a refresh cannot replay a consumed challenge.
  useEffect(() => {
    const params = new URLSearchParams(window.location.search)
    const challenge = params.get('mfa_challenge')
    if (!challenge) return
    setMfaChallenge(challenge)
    params.delete('mfa_challenge')
    const query = params.toString()
    window.history.replaceState(
      null,
      '',
      `${window.location.pathname}${query ? `?${query}` : ''}${window.location.hash}`,
    )
  }, [])

  // Pro LDAP: the form authenticates against the directory (default
  // when enabled); a link lets the user fall back to their local account.
  const [loginMode, setLoginMode] = useState<'local' | 'ldap'>(
    ldapEnabled ? 'ldap' : 'local',
  )

  const formSchema = getFormSchema(t)
  const form = useForm<LoginFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: {
      username: '',
      password: '',
      code: '',
    },
  })

  const mutation = useMutation({
    mutationFn: (data: LoginFormValues) => {
      if (mfaChallenge) {
        return mfaVerify(mfaChallenge, data.code ?? '')
      }
      if (loginMode === 'ldap') {
        return ldapLogin({
          username: data.username ?? '',
          password: data.password ?? '',
        })
      }
      return login(data)
    },
    retry: 0,
  });

  function handleLoginSuccess(result: LoginResult) {
    // Forced first-login change: the credentials are right, but no session was
    // issued. Only the one-time ticket can unlock the change-password form.
    if (result.must_change_password && result.change_ticket) {
      onMustChangePassword?.(result.change_ticket)
      return
    }

    // Two-factor step: the server asks for a TOTP code before issuing a token.
    if (result.mfa_required && result.mfa_challenge) {
      setMfaChallenge(result.mfa_challenge)
      return
    }

    if (result.success && result.access_token) {
      // A new login must never inherit the previous account's cached data.
      clearSessionState(queryClient)
      rememberNavLayout(result.nav_layout)
      setToken(result);

      if (isTheme(result.theme)) {
        setTheme(result.theme);
      }

      if (result.language) {
        i18n.changeLanguage(result.language);
      }

      navigate({ to: '/' });
    }
  }

  function runSubmit(data: LoginFormValues) {
    if (isLoading) return
    setIsLoading(true)

    mutation.mutate(data, {
      onSuccess: (result) => {
        if (!result.success) {
          toast({
            variant: "destructive",
            title: t('auth.loginFailed'),
            description: `${result.error_message!}`,
            action: <ToastAction altText={t('common.tryAgain')}>{t('common.tryAgain')}</ToastAction>,
          })
          setIsLoading(false);
          return
        }
        handleLoginSuccess(result)
        setIsLoading(false);
      },
      onError: (error) => {
        const { t } = i18n
        if (error instanceof AxiosError && error.response && error.response.status === 401) {
          toast({
            variant: "destructive",
            title: t('auth.loginFailed'),
            description: t('auth.invalidPassword'),
            action: <ToastAction altText={t('common.tryAgain')}>{t('common.tryAgain')}</ToastAction>,
          })
        } else if (isTooManyRequests(error)) {
          // The server throttles login-family calls per IP. Say how long the
          // wait is instead of Axios' "Request failed with status code 429".
          const wait = retryAfterSeconds(error)
          toast({
            variant: "destructive",
            title: t('auth.loginFailed'),
            description: wait
              ? t(
                  'auth.tooManyAttempts',
                  'Too many attempts. Please wait {{seconds}} seconds and try again.',
                  { seconds: wait },
                )
              : errorMessage(error),
            action: <ToastAction altText={t('common.tryAgain')}>{t('common.tryAgain')}</ToastAction>,
          })
        } else {
          toast({
            variant: "destructive",
            title: t('auth.somethingWentWrong'),
            description: errorMessage(error),
            action: <ToastAction altText={t('common.tryAgain')}>{t('common.tryAgain')}</ToastAction>,
          })
        }
        setIsLoading(false)
      }
    });
  }

  async function onSubmit(data: LoginFormValues) {
    if (mfaChallenge && (!data.code || data.code.trim().length !== 6)) {
      toast({
        variant: "destructive",
        title: t('auth.mfaCodeRequired', 'Please enter the 6-digit code from your authenticator app.'),
      })
      return
    }

    runSubmit(data)
  }

  // The sixth digit verifies immediately; the button stays as the fallback for
  // editing an already-complete code and submitting it again.
  function submitCode(code: string) {
    if (code.length !== 6 || isLoading) return
    runSubmit({ ...form.getValues(), code })
  }

  return (
    <div className={cn('grid gap-6', className)} {...props}>
      <Form {...form}>
        {/* The TOTP step stays outside any <form>: with the sign-in fields
            gone, a password manager would otherwise read this lone field as
            part of the login form and fill it on load. */}
        {mfaChallenge ? (
          <div className='grid gap-5'>
            <p className='text-sm text-muted-foreground'>
              {t('auth.mfaLoginDesc', 'Enter the 6-digit code shown in your authenticator app to finish signing in.')}
            </p>
            <FormField
              control={form.control}
              name='code'
              render={({ field }) => (
                <FormItem className='space-y-2'>
                  <FormLabel>{t('auth.mfaCodePlaceholder', 'Authentication code')}</FormLabel>
                  <FormControl>
                    <OtpInput
                      value={field.value ?? ''}
                      onChange={(value) => {
                        field.onChange(value)
                        if (value.length === 6) submitCode(value)
                      }}
                      autoFocus
                      className='justify-center py-1'
                    />
                  </FormControl>
                  <FormMessage />
                </FormItem>
              )}
            />
            <Button
              type='button'
              size='lg'
              className='mt-1 w-full'
              disabled={isLoading}
              onClick={() => form.handleSubmit(onSubmit)()}
            >
              {isLoading ? <Loader2 className='animate-spin' /> : <KeyRound size={16} className='mr-2' />}
              {t('auth.mfaVerify', 'Verify')}
            </Button>
          </div>
        ) : (
          <form onSubmit={form.handleSubmit(onSubmit)}>
            <div className='grid gap-5'>
              <FormField
                control={form.control}
                name='username'
                render={({ field }) => (
                  <FormItem className='space-y-2'>
                    <FormLabel>{t('auth.username')}</FormLabel>
                    <FormControl>
                      <IconField
                        icon={<User size={16} />}
                        autoFocus
                        autoComplete='username'
                        {...field}
                      />
                    </FormControl>
                    <FormMessage />
                  </FormItem>
                )}
              />
              <FormField
                control={form.control}
                name='password'
                render={({ field }) => (
                  <FormItem className='space-y-2'>
                    <FormLabel>{t('auth.password')}</FormLabel>
                    <FormControl>
                      <PasswordField
                        autoComplete='current-password'
                        placeholder='********'
                        {...field}
                      />
                    </FormControl>
                    <FormMessage />
                  </FormItem>
                )}
              />
              <Button size='lg' className='mt-1 w-full' disabled={isLoading}>
                {isLoading ? <Loader2 className='animate-spin' /> : <LogIn size={16} className='mr-2' />}
                {t('auth.login')}
              </Button>

              {isPro && (
                <>
                  <Button
                    variant='outline'
                    size='lg'
                    className='w-full'
                    type='button'
                    onClick={() => {
                      if (!ssoEnabled) {
                        toast({
                          title: t('auth.ssoNotEnabled'),
                          description: t('auth.ssoNotEnabledDesc'),
                        })
                      } else if (ssoUnavailable) {
                        // Fresh probe says the provider is down. Navigating
                        // would just hang and bounce back; tell the user
                        // now and point them at the local login above.
                        toast({
                          variant: 'destructive',
                          title: t('auth.ssoUnavailable'),
                        })
                      } else {
                        window.location.href = resolveApiUrl('/api/auth/oidc/login')
                      }
                    }}
                  >
                    <Shield size={16} className='mr-2' />
                    {t('auth.ssoLogin')}
                  </Button>
                  {ssoUnavailable && (
                    <p className='text-center text-xs font-medium text-destructive'>
                      {t('auth.ssoUnavailable')}
                    </p>
                  )}
                </>
              )}

              {/* `ldapEnabled` already means "Pro/Enterprise + flag set" — the
                  server folds the license into it so the form can never
                  offer a mode the login endpoint would refuse. */}
              {ldapEnabled && (
                <Button
                  variant='link'
                  className='w-full'
                  type='button'
                  onClick={() => setLoginMode((m) => (m === 'ldap' ? 'local' : 'ldap'))}
                >
                  {loginMode === 'ldap'
                    ? t('auth.localLogin', 'Sign in with your local account')
                    : t('auth.ldapLogin', 'Sign in with LDAP')}
                </Button>
              )}
            </div>
          </form>
        )}
      </Form>
    </div>
  )
}
