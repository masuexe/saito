fn main() {
    println!("cargo:rustc-check-cfg=cfg(has_embedded_setup)");
    println!("cargo:rerun-if-env-changed=SAITO_VELOPACK_SETUP");
    println!("cargo:rerun-if-env-changed=SAITO_WINDOWS_ICON");
    println!("cargo:rerun-if-env-changed=SAITO_CANARY");

    if let Ok(setup_path) = std::env::var("SAITO_VELOPACK_SETUP")
        && !setup_path.trim().is_empty()
    {
        println!("cargo:rerun-if-changed={setup_path}");
        println!("cargo:rustc-cfg=has_embedded_setup");
    }

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_manifest(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="EXESSRHub.Saito.Installer" type="win32"/>
  <description>Saito Setup</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true</dpiAware>
    </windowsSettings>
  </application>
</assembly>"#,
        );
        if let Ok(icon) = std::env::var("SAITO_WINDOWS_ICON")
            && !icon.trim().is_empty()
        {
            println!("cargo:rerun-if-changed={icon}");
            res.set_icon(&icon);
        }
        res.compile().expect("embedding Windows installer resources");
    }
}
