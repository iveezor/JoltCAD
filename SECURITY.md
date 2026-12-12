# Using JoltCAD safely

JoltCAD runs with the file permissions of the account that starts it. The MCP server uses local standard input and output. It has no network listener or authentication layer. Configure it only in trusted clients. Review what file and shell access those clients have independently of JoltCAD.

- Work in a dedicated project directory. Use a copy when opening unfamiliar scenes and textures. Keep backups of valuable source files and PNGs outside that directory.
- A client with edit access can read the scene, modify it, clear it with the current revision and create local output files. Revisions help coordinate edits. They do not grant or limit access.
- Resource limits reduce accidental overload. Costly geometry, large images and frame sequences can still use substantial memory, CPU and disk space.
- Check [download hashes](docs/BUILDING.md) against a trusted copy. A matching checksum detects corruption. It does not establish who published the files.

Official desktop releases may contact GitHub for [signed application updates](docs/BUILDING.md#automatic-updates). Set `JOLTCAD_NO_UPDATE=1` to disable automatic updates and use the original installation. Never accept an update signing key from a downloaded package. Release maintainers should restrict writes to main and review changes to the workflow and signing script. The signing key is separate from OS publisher credentials.

## Report a problem

Use **Security → Report a vulnerability** on the repository if private reporting is available. Otherwise contact the maintainer through an established private channel. Keep sensitive details out of public issues. Include the JoltCAD version, OS, affected workflow, observed behavior and a minimal project with personal data removed.
