namespace SoftEther.VPNServerRpc
{
    /// <summary>
    /// Type of Virtual Hub
    /// </summary>
    public enum VpnRpcHubType
    {
        /// <summary>
        /// Stand-alone HUB
        /// </summary>
        Standalone = 0,

        FarmStatic = 1,

        FarmDynamic = 2,
    }

    /// <summary>
    /// Virtual Hub list item
    /// </summary>
    public class VpnRpcEnumHubItem
    {
        /// <summary>
        /// The name of the Virtual Hub
        /// </summary>
        public string HubName_str;

        public VpnRpcHubType HubType_u32;

        public DateTime LastCommTime_dt;

        /// <summary>
        /// Broadcast bytes (Recv)
        /// </summary>
        [JsonProperty("Recv.BroadcastBytes_u64")]
        public ulong Recv_BroadcastBytes_u64;

        public byte[] Cert_bin;

        public uint[] Ports_u32;

        public string Type_str;
    }

    public class VpnRpcEnumHub
    {
        public uint NumHub_u32;

        public VpnRpcEnumHubItem[] HubList;
    }

    public class VpnRpcCollide
    {
        public string Name_str;

        public string Name_utf;

        public bool Online_bool;
    }

    public class VpnAdminOption
    {
        public string Name_str;
    }

    public class VpnRpcAdminOption
    {
        public VpnAdminOption[] AdminOptionList;
    }

    public class VpnAccess
    {
        public uint Id_u32;
    }
}
