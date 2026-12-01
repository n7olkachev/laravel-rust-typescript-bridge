export type HttpMethod = 'get' | 'head' | 'post' | 'put' | 'patch' | 'delete' | 'options';

export type QueryValue = string | number | boolean | null | undefined | QueryValue[] | { [key: string]: QueryValue };

export type QueryParams = Record<string, QueryValue>;

export type RouteQueryOptions = {
    /** Query parameters to add to the URL. */
    query?: QueryParams;
    /** Query parameters to merge into the current page's query string. A `null` removes a parameter. */
    mergeQuery?: QueryParams;
};

/** A URL and the method that requests it. Inertia's `<Link>`, `router`, and `useForm` accept one. */
export type RouteDefinition<TMethod extends HttpMethod = HttpMethod> = {
    url: string;
    method: TMethod;
};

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
export type RouteArgs<TParams = never> = [TParams] extends [never]
    ? [options?: RouteQueryOptions]
    : undefined extends TParams
      ? [args?: Exclude<TParams, undefined>, options?: RouteQueryOptions]
      : [args: TParams, options?: RouteQueryOptions];

/** The method an HTML form sends for a route's method: any method but `GET` goes through `POST`. */
export type FormMethod<TMethod extends HttpMethod> = TMethod extends 'get' | 'head' | 'options' ? 'get' : 'post';

/** `route.form(..)`, and `route.form.patch(..)` for each method an HTML form can submit. */
export type RouteFormHelper<TParams, TMethods extends readonly HttpMethod[]> = {
    (...args: RouteArgs<TParams>): RouteFormDefinition<FormMethod<TMethods[0]>>;
} & {
    [TMethod in Exclude<TMethods[number], 'head' | 'options'>]: (
        ...args: RouteArgs<TParams>
    ) => RouteFormDefinition<FormMethod<TMethod>>;
};

/** A route: call it for its URL and method, or use `.url(..)`, `.get(..)`, and `.form(..)`. */
export type RouteHelper<TParams, TMethods extends readonly HttpMethod[]> = {
    (...args: RouteArgs<TParams>): RouteDefinition<TMethods[0]>;
    /** The route's methods and its URI pattern. */
    readonly definition: { readonly methods: TMethods; readonly url: string };
    /** The route's URL. */
    url(...args: RouteArgs<TParams>): string;
    /** The `action` and `method` of an HTML form that submits to the route. */
    form: RouteFormHelper<TParams, TMethods>;
} & {
    [TMethod in TMethods[number]]: (...args: RouteArgs<TParams>) => RouteDefinition<TMethod>;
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
 * The generated route files call this once per route.
 */
export function defineRoute<TParams, TMethods extends readonly [HttpMethod, ...HttpMethod[]]>(
    methods: TMethods,
    uri: string,
    domain: string | null,
    params: readonly RouteParamSpec[],
): RouteHelper<TParams, TMethods> {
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

    return helper as unknown as RouteHelper<TParams, TMethods>;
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
