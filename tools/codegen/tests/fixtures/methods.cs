        /// <summary>
        /// Get List of Virtual Hubs (Async mode). Use this to get a list of existing Virtual Hubs.
        /// </summary>
        public async Task<VpnRpcEnumHub> EnumHubAsync(VpnRpcEnumHub t) => await CallAsync<VpnRpcEnumHub>("EnumHub", t);

        /// <summary>
        /// Get List of Virtual Hubs (Sync mode). Use this to get a list of existing Virtual Hubs.
        /// </summary>
        public VpnRpcEnumHub EnumHub(VpnRpcEnumHub t) => EnumHubAsync(t).Result;

        /// <summary>
        /// Get the list of capabilities (Async mode).
        /// </summary>
        public async Task<VpnCapslist> GetCapsAsync() => await CallAsync<VpnCapslist>("GetCaps", new VpnCapslist());

        public async Task<VpnVhOption> GetSecureNATOptionAsync(VpnVhOption input_param) => await CallAsync<VpnVhOption>("GetSecureNATOption", input_param);

        public async Task<VpnRpcEnumDhcp> EnumDHCPAsync(VpnRpcEnumDhcp t) => await CallAsync<VpnRpcEnumDhcp>("EnumDHCP", t);
