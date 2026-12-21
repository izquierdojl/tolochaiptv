---
name: sdd-clarify
description: "Aclarar la especificación (speckit-clarify con opus)"
argument-hint: "Áreas a aclarar (opcional)"
model: opus
disable-model-invocation: true
---

Lee `.claude/skills/speckit-clarify/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-clarify`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
