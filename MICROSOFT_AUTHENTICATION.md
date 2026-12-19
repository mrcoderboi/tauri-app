# BlockLauncher Microsoft Authentication

BlockLauncher uses Microsoft Entra Authorization Code Flow with PKCE for
personal Microsoft accounts. It does not use the Modrinth SISU architecture.

## Registered application

- Client ID: `a666ee16-848c-4154-9918-d1fafbb537ca`
- Platform: mobile and desktop application
- Redirect URI: `http://localhost/callback`
- Client secret: none

The Client ID is configurable at runtime through Services & APIs ->
Microsoft authentication client ID. The supplied public ID is the default.

## OAuth request

The authorization authority is:

`https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize`

The token authority is:

`https://login.microsoftonline.com/consumers/oauth2/v2.0/token`

The requested scopes are:

`XboxLive.SignIn offline_access`

No `User.Read` or other unrelated scope is requested. `offline_access` enables
refresh-token issuance. The authorization request uses `response_type=code`,
PKCE S256, and the exact runtime redirect URI.

## Callback

BlockLauncher binds only `127.0.0.1:0`, lets macOS assign an available
unprivileged port, and retrieves it with `local_addr()`. The runtime redirect
URI is `http://localhost:{PORT}/callback`.

The callback path must be exactly `/callback`. The listener validates the
host, assigned port, path, OAuth state, and authorization code.

The listener is closed after success, failure, browser-open failure, or
timeout. No administrator privileges or sudo are required.

## Authentication stages

1. Microsoft application configuration
2. Browser callback listener
3. Microsoft authorization request
4. Microsoft authorization-code exchange
5. Microsoft refresh token
6. Xbox authentication
7. XSTS authentication
8. Minecraft access token
9. Minecraft entitlement
10. Minecraft profile

The actual authority and scope are logged without authorization codes or
tokens. Authentication failures identify the exact stage.

## Current test result

The personal-authority authorization endpoint accepted the registered Client
ID, runtime redirect URI shape, `response_type=code`, and scopes
`XboxLive.SignIn offline_access`, returning HTTP 302 to the Microsoft sign-in
flow.

Live sign-in was not attempted because it requires an interactive browser
session and Microsoft account consent.
