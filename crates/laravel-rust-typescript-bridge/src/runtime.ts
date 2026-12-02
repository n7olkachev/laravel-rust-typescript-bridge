export type HttpMethod = 'get' | 'head' | 'post' | 'put' | 'patch' | 'delete' | 'options';

export type QueryValue = string | number | boolean | null | undefined | QueryValue[] | { [key: string]: QueryValue };

export type QueryParams = Record<string, QueryValue>;

/**
 * What a route takes and answers with, as its handler's signature says: the request's input, the
 * query string, and the JSON of the response. A route has a key for each that its handler names.
 */
export type RouteTypes = { input?: unknown; query?: unknown; output?: unknown };

/** A type, alone or with other keys beside its own. */
type WithOthers<T> = T | (T & { [key: string]: unknown });

/** The query parameters of a route's options: the ones its handler reads, typed, and any others. */
export type RouteQueryOptions<TTypes extends RouteTypes = RouteTypes> = {
    /** Query parameters to add to the URL. */
    query?: TTypes extends { query: infer TQuery } ? WithOthers<TQuery> : QueryParams;
    /** Query parameters to merge into the current page's query string. A `null` removes a parameter. */
    mergeQuery?: TTypes extends { query: infer TQuery }
        ? WithOthers<{ [TKey in keyof TQuery]?: TQuery[TKey] | null }>
        : QueryParams;
};

/** A URL and the method that requests it. Inertia's `<Link>`, `router`, and `useForm` accept one. */
export type RouteDefinition<TMethod extends HttpMethod = HttpMethod, TTypes extends RouteTypes = RouteTypes> = {
    url: string;
    method: TMethod;
    /** Never set. It carries the route's types, for `RouteInput`, `RouteQuery`, and `RouteOutput`. */
    readonly '~types'?: TTypes;
};

/** The types that a route's helper, or what the helper returns, carries. */
type TypesOf<T> = T extends { readonly '~types'?: infer TTypes } ? NonNullable<TTypes> : never;

/**
 * The input that a route takes: the type that its handler validates the request into. It's
 * `unknown` for a route whose handler doesn't say.
 *
 * ```ts
 * const form = useForm<RouteInput<typeof store>>({ title: '', body: '' });
 * ```
 */
export type RouteInput<T> = TypesOf<T> extends { input: infer TInput } ? TInput : unknown;

/** The query string that a route's handler reads, or any query parameters for one that doesn't say. */
export type RouteQuery<T> = TypesOf<T> extends { query: infer TQuery } ? TQuery : QueryParams;

/**
 * What a route answers with: the JSON that its handler returns, `string` for text, and `void`
 * for no content. It's `unknown` for a route whose handler doesn't say, or answers with a page.
 *
 * ```ts
 * const post: RouteOutput<typeof show> = await response.json();
 * ```
 */
export type RouteOutput<T> = TypesOf<T> extends { output: infer TOutput } ? TOutput : unknown;

/** The `action` and `method` of an HTML form, as in `<form {...update.form(post)}>`. */
export type RouteFormDefinition<TMethod extends 'get' | 'post' = 'get' | 'post'> = {
    action: string;
    method: TMethod;
};

/** A route parameter: its value, or an object that holds the value under `TKey`, such as a model. */
export type RouteParam<TKey extends string = 'id'> = string | number | { [K in TKey]: string | number };

/** A route parameter's name, the key that reads it from an object, and whether it spans segments. */
export type RouteParamSpec = readonly [name: string, key: string, wildcard?: boolean];

/** The arguments of a route's helpers: the route's parameters, when it has any, then the options. */
export type RouteArgs<TParams = never, TTypes extends RouteTypes = RouteTypes> = [TParams] extends [never]
    ? [options?: RouteQueryOptions<TTypes>]
    : undefined extends TParams
      ? [args?: Exclude<TParams, undefined>, options?: RouteQueryOptions<TTypes>]
      : [args: TParams, options?: RouteQueryOptions<TTypes>];

/** The method an HTML form sends for a route's method: any method but `GET` goes through `POST`. */
export type FormMethod<TMethod extends HttpMethod> = TMethod extends 'get' | 'head' | 'options' ? 'get' : 'post';

/** `route.form(..)`, and `route.form.patch(..)` for each method an HTML form can submit. */
export type RouteFormHelper<
    TParams,
    TMethods extends readonly HttpMethod[],
    TTypes extends RouteTypes = RouteTypes,
> = {
    (...args: RouteArgs<TParams, TTypes>): RouteFormDefinition<FormMethod<TMethods[0]>>;
} & {
    [TMethod in Exclude<TMethods[number], 'head' | 'options'>]: (
        ...args: RouteArgs<TParams, TTypes>
    ) => RouteFormDefinition<FormMethod<TMethod>>;
};

/**
 * A route: call it for its URL and method, or use `.url(..)`, `.get(..)`, and `.form(..)`. It
 * carries the types of what the route takes and answers with, when its handler's signature says.
 */
export type RouteHelper<TParams, TMethods extends readonly HttpMethod[], TTypes extends RouteTypes = RouteTypes> = {
    (...args: RouteArgs<TParams, TTypes>): RouteDefinition<TMethods[0], TTypes>;
    /** The route's methods and its URI pattern. */
    readonly definition: { readonly methods: TMethods; readonly url: string };
    /** The route's URL. */
    url(...args: RouteArgs<TParams, TTypes>): string;
    /** The `action` and `method` of an HTML form that submits to the route. */
    form: RouteFormHelper<TParams, TMethods, TTypes>;
    /** Never set. It carries the route's types, for `RouteInput`, `RouteQuery`, and `RouteOutput`. */
    readonly '~types'?: TTypes;
} & {
    [TMethod in TMethods[number]]: (...args: RouteArgs<TParams, TTypes>) => RouteDefinition<TMethod, TTypes>;
};

let routeBase = '';

/**
 * Prefix every route URL with a base: the path that the application or a package's panel is
 * mounted at, such as `/admin`, or another origin, such as `https://api.example.com`. Call it
 * once, before building URLs.
 */
export function setRouteBase(base: string): void {
    const trimmed = base.replace(/\/+$/, '');
    routeBase = trimmed === '' || trimmed.startsWith('/') || hasOrigin(trimmed) ? trimmed : `/${trimmed}`;
}

/** The base that `setRouteBase` set, or an empty string. */
export function getRouteBase(): string {
    return routeBase;
}

function hasOrigin(url: string): boolean {
    return /^([a-z][a-z0-9+.-]*:)?\/\//i.test(url);
}

function appendQuery(pairs: [string, string][], key: string, value: QueryValue): void {
    if (value === undefined || value === null) {
        return;
    }
    if (Array.isArray(value)) {
        for (const item of value) {
            appendQuery(pairs, `${key}[]`, item);
        }
        return;
    }
    if (typeof value === 'object') {
        for (const subKey of Object.keys(value)) {
            appendQuery(pairs, `${key}[${subKey}]`, value[subKey]);
        }
        return;
    }
    pairs.push([key, typeof value === 'boolean' ? (value ? '1' : '0') : String(value)]);
}

function decodeQueryComponent(text: string): string {
    try {
        return decodeURIComponent(text.replace(/\+/g, ' '));
    } catch {
        return text;
    }
}

function currentQuery(): [string, string][] {
    const search = (globalThis as { location?: { search?: string } }).location?.search ?? '';
    const pairs: [string, string][] = [];
    for (const part of search.replace(/^\?/, '').split('&')) {
        if (part === '') {
            continue;
        }
        const separator = part.indexOf('=');
        const key = separator === -1 ? part : part.slice(0, separator);
        const value = separator === -1 ? '' : part.slice(separator + 1);
        pairs.push([decodeQueryComponent(key), decodeQueryComponent(value)]);
    }
    return pairs;
}

/** The query string of a route's options, with its leading `?`, or an empty string. */
export function queryParams(options?: RouteQueryOptions): string {
    if (!options || (!options.query && !options.mergeQuery)) {
        return '';
    }

    let pairs: [string, string][] = [];
    if (options.mergeQuery) {
        pairs = currentQuery();
        for (const key of Object.keys(options.mergeQuery)) {
            pairs = pairs.filter(([existing]) => existing !== key && !existing.startsWith(`${key}[`));
            appendQuery(pairs, key, options.mergeQuery[key]);
        }
    }
    if (options.query) {
        for (const key of Object.keys(options.query)) {
            appendQuery(pairs, key, options.query[key]);
        }
    }

    const query = pairs.map(([key, value]) => `${encodeURIComponent(key)}=${encodeURIComponent(value)}`).join('&');
    return query === '' ? '' : `?${query}`;
}

function resolveRouteParams(params: readonly RouteParamSpec[], args: unknown): Record<string, string | undefined> {
    const values: Record<string, string | undefined> = {};
    if (args === undefined || args === null) {
        return values;
    }

    params.forEach(([name, key], index) => {
        let raw: unknown;
        if (Array.isArray(args)) {
            raw = args[index];
        } else if (typeof args === 'object') {
            const named = args as Record<string, unknown>;
            // A route's only parameter may be given as the object that holds it, such as a model.
            raw = name in named ? named[name] : params.length === 1 ? args : undefined;
        } else if (params.length === 1) {
            raw = args;
        }

        if (raw !== undefined && raw !== null && typeof raw === 'object') {
            raw = (raw as Record<string, unknown>)[key];
        }
        if (raw !== undefined && raw !== null) {
            values[name] = String(raw);
        }
    });

    return values;
}

function fillTemplate(
    template: string,
    delimiter: '/' | '.',
    values: Record<string, string | undefined>,
    wildcards: readonly string[],
): string {
    const filled: string[] = [];
    let omitted: string | null = null;

    for (const segment of template.split(delimiter)) {
        let text = '';
        let skip = false;

        for (let index = 0; index < segment.length; index += 1) {
            const character = segment.charAt(index);
            // `{{` and `}}` are literal braces.
            if ((character === '{' || character === '}') && segment.charAt(index + 1) === character) {
                text += character;
                index += 1;
                continue;
            }
            const end = character === '{' ? segment.indexOf('}', index) : -1;
            if (end === -1) {
                text += character;
                continue;
            }

            // `{name}`, `{name?}`, `{*name}`, or `{name:key}`.
            const placeholder = segment.slice(index + 1, end);
            const optional = placeholder.endsWith('?');
            const name = placeholder.replace(/\?$/, '').replace(/^\*/, '').split(':')[0] ?? '';
            const value = values[name];
            if (value === undefined || value === '') {
                if (!optional) {
                    throw new Error(`The route parameter "${name}" is missing.`);
                }
                skip = true;
                omitted = omitted ?? name;
                break;
            }
            text += wildcards.includes(name)
                ? value.split('/').map(encodeURIComponent).join('/')
                : encodeURIComponent(value);
            index = end;
        }

        if (skip) {
            continue;
        }
        if (omitted !== null) {
            throw new Error(`The route parameter "${omitted}" is missing, but a parameter after it has a value.`);
        }
        filled.push(text);
    }

    return filled.join(delimiter);
}

/** Build a route's URL from its URI and domain patterns and the parameters its helper received. */
export function buildRouteUrl(
    uri: string,
    domain: string | null,
    params: readonly RouteParamSpec[],
    args: unknown,
    options?: RouteQueryOptions,
): string {
    const values = resolveRouteParams(params, args);
    const wildcards = params.filter(([, , wildcard]) => wildcard === true).map(([name]) => name);
    const path = fillTemplate(uri, '/', values, wildcards).replace(/^\/?/, '/');
    // A route on a domain of its own keeps the base's path, but not the base's origin.
    const host = domain === null ? '' : `//${fillTemplate(domain, '.', values, [])}`;
    const base = host !== '' && hasOrigin(routeBase) ? routeBase.replace(/^([a-z][a-z0-9+.-]*:)?\/\/[^/]*/i, '') : routeBase;
    const root = host !== '' || base !== '' ? '' : '/';

    return `${host}${base}${path === '/' ? root : path}${queryParams(options)}`;
}

/**
 * Define a route's helper from its methods, its URI and domain patterns, and its parameters.
 * The generated route files call this once per route, with the types of what the route takes
 * and answers with.
 */
export function defineRoute<
    TParams,
    TMethods extends readonly [HttpMethod, ...HttpMethod[]],
    TTypes extends RouteTypes = RouteTypes,
>(
    methods: TMethods,
    uri: string,
    domain: string | null,
    params: readonly RouteParamSpec[],
): RouteHelper<TParams, TMethods, TTypes> {
    // A route without parameters takes its options first.
    const split = (args: unknown[]): [unknown, RouteQueryOptions | undefined] =>
        params.length === 0
            ? [undefined, args[0] as RouteQueryOptions | undefined]
            : [args[0], args[1] as RouteQueryOptions | undefined];

    const url = (...args: unknown[]): string => {
        const [routeArgs, options] = split(args);
        return buildRouteUrl(uri, domain, params, routeArgs, options);
    };

    const to =
        (method: HttpMethod) =>
        (...args: unknown[]): RouteDefinition => ({ url: url(...args), method });

    // An HTML form sends `GET` or `POST`, so it names any other method in `_method`.
    const formTo =
        (method: HttpMethod) =>
        (...args: unknown[]): RouteFormDefinition => {
            const [routeArgs, options] = split(args);
            const spoofed = method === 'put' || method === 'patch' || method === 'delete';
            const query = spoofed ? { ...options, query: { _method: method.toUpperCase(), ...options?.query } } : options;

            return {
                action: buildRouteUrl(uri, domain, params, routeArgs, query),
                method: method === 'get' || method === 'head' || method === 'options' ? 'get' : 'post',
            };
        };

    const helper = to(methods[0]) as unknown as Record<string, unknown>;
    const form = formTo(methods[0]) as unknown as Record<string, unknown>;
    Object.assign(helper, { definition: { methods, url: uri }, url, form });
    for (const method of methods) {
        helper[method] = to(method);
        if (method !== 'head' && method !== 'options') {
            form[method] = formTo(method);
        }
    }

    return helper as unknown as RouteHelper<TParams, TMethods, TTypes>;
}

/** The part of the browser's `Response` that `send` reads, so the runtime needs no DOM types. */
type FetchedResponse = {
    ok: boolean;
    status: number;
    headers: { get(name: string): string | null };
    text(): Promise<string>;
};

/** What `send` takes besides a route and its input. */
export type SendOptions = {
    /** Headers to send, beside the ones that `send` sets or instead of them. */
    headers?: Record<string, string>;
    /** What sends the request, instead of the global `fetch`. */
    fetch?: (url: string, init: Record<string, unknown>) => Promise<FetchedResponse>;
    /** Anything else is passed to `fetch`, such as `signal` or `credentials`. */
    [option: string]: unknown;
};

/** What `send` takes after a route: the route's input, when its handler takes one, and options. */
export type SendArgs<TRoute> =
    TypesOf<TRoute> extends { input: infer TInput }
        ? [input: TInput, options?: SendOptions]
        : [input?: unknown, options?: SendOptions];

/** A response that says its request failed, as `send` throws it. */
export class RouteError extends Error {
    /** The response's status, such as `422`. */
    readonly status: number;
    /** The response's body: parsed, when it's JSON. */
    readonly data: unknown;

    constructor(status: number, data: unknown) {
        super(`The request failed with the status ${status}.`);
        this.name = 'RouteError';
        this.status = status;
        this.data = data;
    }

    /** The messages of each field that failed validation, as a `422` response lists them. */
    get errors(): Record<string, string[]> {
        const errors = (this.data as { errors?: unknown } | null | undefined)?.errors;
        return typeof errors === 'object' && errors !== null ? (errors as Record<string, string[]>) : {};
    }
}

type BlobClass = new (...args: never[]) => object;

function isFile(value: unknown): boolean {
    const blob = (globalThis as { Blob?: BlobClass }).Blob;
    return blob !== undefined && value instanceof blob;
}

function hasFile(value: unknown): boolean {
    if (isFile(value)) {
        return true;
    }
    return typeof value === 'object' && value !== null && Object.values(value).some(hasFile);
}

type FormDataLike = { append(name: string, value: unknown): void };

function appendFormData(form: FormDataLike, key: string, value: unknown): void {
    if (value === undefined) {
        return;
    }
    if (value === null || typeof value !== 'object' || isFile(value)) {
        form.append(key, value === null ? '' : typeof value === 'boolean' ? (value ? '1' : '0') : value);
    } else if (value instanceof Date) {
        // As JSON writes a date.
        form.append(key, value.toISOString());
    } else {
        // A list's items are numbered, so an item may be an object of its own.
        for (const [subKey, item] of Object.entries(value)) {
            appendFormData(form, `${key}[${subKey}]`, item);
        }
    }
}

/** The token that Laravel puts in the `XSRF-TOKEN` cookie, for the header that sends it back. */
function xsrfToken(): string | null {
    const cookies = (globalThis as { document?: { cookie?: string } }).document?.cookie ?? '';
    for (const cookie of cookies.split(';')) {
        const separator = cookie.indexOf('=');
        if (separator !== -1 && cookie.slice(0, separator).trim() === 'XSRF-TOKEN') {
            try {
                return decodeURIComponent(cookie.slice(separator + 1).trim());
            } catch {
                return null;
            }
        }
    }
    return null;
}

/**
 * Send a route's request with `fetch`, and return what the route answers with: the parsed JSON,
 * the text, or `undefined` for no content. The input and the answer have the types that the
 * route's handler takes and returns.
 *
 * ```ts
 * const post = await send(show(1));
 * const created = await send(store(), { title: 'Hello', body: '..' });
 * ```
 *
 * The input is sent as JSON, as form data when it holds a file, or in the query string of a
 * `GET` request. A response that isn't successful throws a `RouteError`, which has the
 * response's `status`, its `data`, and a failed validation's `errors`.
 */
export async function send<TRoute extends RouteDefinition>(
    route: TRoute,
    ...rest: SendArgs<TRoute>
): Promise<RouteOutput<TRoute>> {
    const [input, options = {}] = rest as [input?: unknown, options?: SendOptions];
    const { headers: extraHeaders, fetch: customFetch, ...init } = options;
    const fetcher = customFetch ?? (globalThis as { fetch?: NonNullable<SendOptions['fetch']> }).fetch;
    if (fetcher === undefined) {
        throw new Error('There is no `fetch` to send the request with. Pass one as the `fetch` option.');
    }

    const headers: Record<string, string> = { Accept: 'application/json', 'X-Requested-With': 'XMLHttpRequest' };
    // The token goes to the application alone: a URL with an origin of its own doesn't get it.
    const token = hasOrigin(route.url) ? null : xsrfToken();
    if (token !== null) {
        headers['X-XSRF-TOKEN'] = token;
    }

    let url = route.url;
    let body: unknown;
    if (input !== undefined && input !== null) {
        if (route.method === 'get' || route.method === 'head') {
            const query = queryParams({ query: input as QueryParams }).slice(1);
            url += query === '' ? '' : `${url.includes('?') ? '&' : '?'}${query}`;
        } else if (hasFile(input)) {
            // `fetch` writes the content type of form data itself, with its boundary.
            const form = new (globalThis as unknown as { FormData: new () => FormDataLike }).FormData();
            for (const [key, value] of Object.entries(input)) {
                appendFormData(form, key, value);
            }
            body = form;
        } else {
            headers['Content-Type'] = 'application/json';
            body = JSON.stringify(input);
        }
    }

    const response = await fetcher(url, {
        ...init,
        method: route.method.toUpperCase(),
        headers: { ...headers, ...extraHeaders },
        ...(body === undefined ? {} : { body }),
    });

    const text = await response.text();
    const isJson = (response.headers.get('content-type') ?? '').includes('json');
    const data: unknown = text === '' ? undefined : isJson ? JSON.parse(text) : text;
    if (!response.ok) {
        throw new RouteError(response.status, data);
    }

    return data as RouteOutput<TRoute>;
}

/**
 * Add a group of routes to a route's helper, for a route whose name is also the name of a group,
 * such as `dashboard` and `dashboard.stats`. The helper's own members win.
 */
export function mergeRouteGroup<TRoute extends object, TGroup extends object>(
    route: TRoute,
    group: TGroup,
): TRoute & Omit<TGroup, keyof TRoute> {
    for (const key of Object.keys(group)) {
        if (!Object.prototype.propertyIsEnumerable.call(route, key)) {
            Object.defineProperty(route, key, {
                value: (group as Record<string, unknown>)[key],
                enumerable: true,
                configurable: true,
                writable: true,
            });
        }
    }
    return route as TRoute & Omit<TGroup, keyof TRoute>;
}
