<?php
/**
 * litePanel provisioning module for WHMCS.
 *
 * Server setup in WHMCS: hostname (and port, default 8899), "Secure" ticked for HTTPS,
 * and a litePanel API token with the "write" scope in the "Access Hash" field
 * (or in the Password field). Create the token under Profile > API tokens, signed in
 * as the admin or as the reseller that should own the accounts.
 *
 * License: AGPL-3.0, like litePanel.
 */

if (!defined('WHMCS')) {
    die('This file cannot be accessed directly');
}

use WHMCS\Database\Capsule;

function litepanel_MetaData()
{
    return [
        'DisplayName' => 'litePanel',
        'APIVersion' => '1.1',
        'RequiresServer' => true,
        'DefaultNonSSLPort' => '8899',
        'DefaultSSLPort' => '8899',
        'ServiceSingleSignOnLabel' => 'Log in to litePanel',
        'AdminSingleSignOnLabel' => 'Log in to litePanel',
    ];
}

function litepanel_ConfigOptions()
{
    return [
        'Package' => [
            'Type' => 'text',
            'Size' => '40',
            'Loader' => 'litepanel_PackageLoader',
            'SimpleMode' => true,
            'Description' => 'The litePanel package. A reseller package creates a reseller account.',
        ],
    ];
}

/** Lists the server's packages for the product setup page. */
function litepanel_PackageLoader(array $params)
{
    $list = [];
    foreach (litepanel_api($params, 'GET', '/api/packages') as $p) {
        $list[$p['name']] = $p['name'] . ($p['kind'] === 'reseller' ? ' (reseller)' : '');
    }
    return $list;
}

// ---------- API ----------

function litepanel_base(array $params)
{
    $host = trim($params['serverhostname'] ?: $params['serverip']);
    if ($host === '') {
        throw new Exception('The server has no hostname or IP in WHMCS');
    }
    $scheme = !empty($params['serversecure']) ? 'https' : 'http';
    $port = (int) ($params['serverport'] ?: 8899);
    return $scheme . '://' . $host . ':' . $port;
}

function litepanel_token(array $params)
{
    $t = trim((string) ($params['serveraccesshash'] ?: $params['serverpassword']));
    if (strpos($t, 'lpt_') !== 0) {
        throw new Exception('Put a litePanel API token (starts with lpt_) in the server\'s Access Hash field');
    }
    return $t;
}

/** Calls the litePanel API. Returns the decoded JSON, or throws with litePanel's message. */
function litepanel_api(array $params, $method, $path, $body = null)
{
    $url = litepanel_base($params) . $path;
    $ch = curl_init($url);
    $headers = ['Authorization: Bearer ' . litepanel_token($params), 'Accept: application/json'];
    curl_setopt_array($ch, [
        CURLOPT_CUSTOMREQUEST => $method,
        CURLOPT_RETURNTRANSFER => true,
        CURLOPT_CONNECTTIMEOUT => 10,
        CURLOPT_TIMEOUT => 150,
    ]);
    if ($body !== null) {
        $json = json_encode($body, JSON_UNESCAPED_SLASHES);
        curl_setopt($ch, CURLOPT_POSTFIELDS, $json);
        $headers[] = 'Content-Type: application/json';
    }
    curl_setopt($ch, CURLOPT_HTTPHEADER, $headers);
    $raw = curl_exec($ch);
    $err = curl_error($ch);
    $code = (int) curl_getinfo($ch, CURLINFO_HTTP_CODE);
    curl_close($ch);

    $logBody = $body;
    if (is_array($logBody) && isset($logBody['password'])) {
        $logBody['password'] = '********';
    }
    if (function_exists('logModuleCall')) {
        logModuleCall('litepanel', $method . ' ' . $path, $logBody, $raw, null, [litepanel_token($params)]);
    }
    if ($raw === false) {
        throw new Exception('Could not reach litePanel at ' . litepanel_base($params) . ': ' . $err);
    }
    $data = json_decode($raw, true);
    if ($code >= 400) {
        $msg = is_array($data) && isset($data['error']) ? $data['error'] : 'HTTP ' . $code;
        throw new Exception('litePanel: ' . $msg);
    }
    return $data;
}

/** The litePanel account for this service, or null. */
function litepanel_find(array $params, $username = null)
{
    $u = strtolower(trim($username !== null ? $username : $params['username']));
    if ($u === '') {
        return null;
    }
    $list = litepanel_api($params, 'GET', '/api/accounts?username=' . rawurlencode($u));
    foreach ($list as $a) {
        if ($a['username'] === $u) {
            return $a;
        }
    }
    return null;
}

function litepanel_account(array $params)
{
    $a = litepanel_find($params);
    if (!$a) {
        throw new Exception('litePanel has no account named "' . $params['username'] . '"');
    }
    return $a;
}

function litepanel_package(array $params, $name)
{
    $name = trim((string) $name);
    foreach (litepanel_api($params, 'GET', '/api/packages') as $p) {
        if (strcasecmp($p['name'], $name) === 0) {
            return $p;
        }
    }
    throw new Exception('litePanel has no package named "' . $name . '". Pick one in the product\'s Module Settings.');
}

/**
 * litePanel usernames: 3 to 16 characters, lowercase letters and digits, starting with a letter.
 * Makes one from the WHMCS username or domain, and saves it back to the service when it changed.
 */
function litepanel_username(array $params)
{
    $src = strtolower((string) $params['username']);
    if ($src === '') {
        $src = strtolower(explode('.', (string) $params['domain'])[0]);
    }
    $u = preg_replace('/[^a-z0-9]/', '', $src);
    $u = ltrim($u, '0123456789');
    if (strlen($u) < 3) {
        $u = 'user' . $u;
    }
    $u = substr($u, 0, 12);
    $base = $u;
    for ($i = 0; litepanel_find($params, $u) !== null; $i++) {
        if ($i > 50) {
            throw new Exception('Could not find a free username');
        }
        $u = $base . random_int(1000, 9999);
    }
    if ($u !== $params['username'] && !empty($params['serviceid']) && class_exists(Capsule::class)) {
        Capsule::table('tblhosting')->where('id', $params['serviceid'])->update(['username' => $u]);
    }
    return $u;
}

function litepanel_run(callable $fn)
{
    try {
        $fn();
        return 'success';
    } catch (Exception $e) {
        return $e->getMessage();
    }
}

// ---------- module functions ----------

function litepanel_TestConnection(array $params)
{
    try {
        $me = litepanel_api($params, 'GET', '/api/me');
        $role = isset($me['user']['role']) ? $me['user']['role'] : '';
        if ($role !== 'admin' && $role !== 'reseller') {
            throw new Exception('The token must belong to an admin or a reseller (it belongs to a ' . $role . ')');
        }
        litepanel_api($params, 'GET', '/api/packages');
        return ['success' => true, 'error' => ''];
    } catch (Exception $e) {
        return ['success' => false, 'error' => $e->getMessage()];
    }
}

function litepanel_CreateAccount(array $params)
{
    return litepanel_run(function () use ($params) {
        $pkg = litepanel_package($params, $params['configoption1']);
        $username = litepanel_username($params);
        $acc = litepanel_api($params, 'POST', '/api/accounts', [
            'username' => $username,
            'password' => $params['password'],
            'email' => isset($params['clientsdetails']['email']) ? $params['clientsdetails']['email'] : '',
            'role' => $pkg['kind'] === 'reseller' ? 'reseller' : 'user',
            'package_id' => $pkg['id'],
        ]);
        $domain = strtolower(trim((string) $params['domain']));
        if ($domain !== '' && $pkg['kind'] !== 'reseller') {
            try {
                litepanel_api($params, 'POST', '/api/domains', ['name' => $domain, 'kind' => 'domain', 'user_id' => $acc['id']]);
            } catch (Exception $e) {
                // The account exists; report the domain problem without undoing it.
                throw new Exception('Account created, but the domain was not added: ' . $e->getMessage());
            }
        }
    });
}

function litepanel_SuspendAccount(array $params)
{
    return litepanel_run(function () use ($params) {
        $a = litepanel_account($params);
        if ($a['status'] !== 'suspended') {
            litepanel_api($params, 'POST', '/api/accounts/' . $a['id'] . '/suspend', new stdClass());
        }
    });
}

function litepanel_UnsuspendAccount(array $params)
{
    return litepanel_run(function () use ($params) {
        $a = litepanel_account($params);
        if ($a['status'] === 'suspended') {
            litepanel_api($params, 'POST', '/api/accounts/' . $a['id'] . '/unsuspend', new stdClass());
        }
    });
}

function litepanel_TerminateAccount(array $params)
{
    return litepanel_run(function () use ($params) {
        $a = litepanel_find($params);
        if ($a) {
            litepanel_api($params, 'DELETE', '/api/accounts/' . $a['id']);
        }
    });
}

function litepanel_ChangePassword(array $params)
{
    return litepanel_run(function () use ($params) {
        $a = litepanel_account($params);
        litepanel_api($params, 'PATCH', '/api/accounts/' . $a['id'], ['password' => $params['password']]);
    });
}

function litepanel_ChangePackage(array $params)
{
    return litepanel_run(function () use ($params) {
        $a = litepanel_account($params);
        $pkg = litepanel_package($params, $params['configoption1']);
        litepanel_api($params, 'PATCH', '/api/accounts/' . $a['id'], ['package_id' => $pkg['id']]);
    });
}

/** "Log in to litePanel" for the client (client area) and for staff (admin area). */
function litepanel_ServiceSingleSignOn(array $params)
{
    try {
        $a = litepanel_account($params);
        $r = litepanel_api($params, 'POST', '/api/accounts/' . $a['id'] . '/sso', new stdClass());
        return ['success' => true, 'redirectTo' => litepanel_base($params) . $r['path']];
    } catch (Exception $e) {
        return ['success' => false, 'errorMsg' => $e->getMessage()];
    }
}

/** Opens the panel's own sign-in page from the server list. */
function litepanel_AdminSingleSignOn(array $params)
{
    try {
        return ['success' => true, 'redirectTo' => litepanel_base($params) . '/login'];
    } catch (Exception $e) {
        return ['success' => false, 'errorMsg' => $e->getMessage()];
    }
}

function litepanel_AdminServicesTabFields(array $params)
{
    try {
        $a = litepanel_find($params);
        if (!$a) {
            return ['litePanel' => 'No account named "' . htmlspecialchars($params['username']) . '" on this server'];
        }
        return [
            'litePanel account' => htmlspecialchars($a['username'] . ' (' . $a['role'] . ', ' . $a['status'] . ')'),
            'Package' => htmlspecialchars((string) $a['package']),
            'Domains' => (int) $a['domains'],
        ];
    } catch (Exception $e) {
        return ['litePanel' => htmlspecialchars($e->getMessage())];
    }
}
