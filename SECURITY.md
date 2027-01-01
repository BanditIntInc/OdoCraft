# Security

## Reporting a problem
Please do not describe security problems in public issues or pull requests.

Report them privately instead: open the [Security tab](https://github.com/BanditIntInc/OdoCraft/security)
of this repository and choose **Report a vulnerability**. Only the maintainers and you can see the report.

It helps to include:
- what can go wrong, and how serious you think it is
- the steps that show it, with a small sample file or script if there is one
- the commit you looked at, and your operating system

Please keep the details private until a fix is out.

## What counts
OdoCraft opens files and runs scripts that may come from someone else. Examples of security problems:
- a scene, model or picture file that runs code, or reads or writes files it should not
- a script that gets at files or programs outside OdoCraft

A plain crash or a wrong result without such an effect is an ordinary bug; a public issue is fine for that.
If you are not sure, report it privately.

## Versions
Fixes go into the `main` branch. Please check that the problem is still there in its current state.
