package ekos.talend.codegen;

import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import org.eclipse.core.runtime.NullProgressMonitor;
import org.eclipse.equinox.app.IApplication;
import org.eclipse.equinox.app.IApplicationContext;
import org.talend.commons.CommonsPlugin;
import org.talend.core.CorePlugin;
import org.talend.core.context.RepositoryContext;
import org.talend.core.model.general.Project;
import org.talend.core.model.properties.ProcessItem;
import org.talend.core.model.properties.PropertiesFactory;
import org.talend.core.model.properties.User;
import org.talend.core.model.repository.ERepositoryObjectType;
import org.talend.core.model.repository.IRepositoryViewObject;
import org.talend.core.repository.model.ProxyRepositoryFactory;
import org.talend.core.repository.model.RepositoryFactoryProvider;
import org.talend.designer.codegen.CodeGenInit;
import org.talend.designer.runprocess.ProcessorUtilities;

/**
 * EKOS RFC 0284 spike: the Studio's own code generator, headless. Logs on to the project the
 * workspace (-data) holds, as Talend's CodeGenInit logs on to its temporary one, and generates
 * every job's Java with ProcessorUtilities.generateCode, into the workspace's poms/ (the Studio's
 * Maven layout). One line per job on standard output: "generated <name> <version>" or
 * "failed <name> <version>: <why>".
 *
 * Arguments: the project's technical label, or --prime for a first start that only sets up the
 * Studio's configuration.
 */
public class Generate implements IApplication {
    @Override
    public Object start(IApplicationContext context) throws Exception {
        String[] args = (String[]) context.getArguments().get(IApplicationContext.APPLICATION_ARGS);
        String label = args.length > 0 ? args[args.length - 1] : "";
        System.setProperty("force_full_codegen", "true");
        CommonsPlugin.setHeadless(true);
        RepositoryContext repositoryContext = new RepositoryContext();
        User user = PropertiesFactory.eINSTANCE.createUser();
        user.setLogin("ekos@sandbox.invalid");
        repositoryContext.setUser(user);
        repositoryContext.setFields(new HashMap<>());
        CorePlugin.getContext().putProperty("repositoryContext", repositoryContext);
        ProxyRepositoryFactory factory = ProxyRepositoryFactory.getInstance();
        factory.setRepositoryFactoryFromProvider(RepositoryFactoryProvider.getRepositoriyById("local"));
        factory.initialize();
        if ("--prime".equals(label)) {
            // A first start only: the Studio sets up its configuration (and copies its Maven
            // repository into it), so libraries placed after it stay where they are put.
            System.out.println("primed");
            return IApplication.EXIT_OK;
        }
        // The project folder (a copy, in the workspace) becomes an Eclipse project of it.
        org.eclipse.core.resources.IProject folder =
                org.eclipse.core.resources.ResourcesPlugin.getWorkspace().getRoot().getProject(label);
        if (!folder.exists()) {
            folder.create(new NullProgressMonitor());
        }
        folder.open(new NullProgressMonitor());
        Project[] projects = factory.readProject();
        Project project = Arrays.stream(projects)
                .filter(p -> p.getTechnicalLabel().equalsIgnoreCase(label))
                .findFirst()
                .orElse(null);
        if (project == null) {
            System.out.println("failed project " + label + ": not in the workspace ("
                    + Arrays.toString(Arrays.stream(projects).map(Project::getTechnicalLabel).toArray()) + ")");
            return Integer.valueOf(2);
        }
        factory.logOnProject(project, new NullProgressMonitor());
        System.out.println("logged on " + project.getTechnicalLabel());
        new CodeGenInit().init();
        List<IRepositoryViewObject> jobs = factory.getAll(ERepositoryObjectType.PROCESS);
        int failed = 0;
        for (IRepositoryViewObject o : jobs) {
            String name = o.getLabel() + " " + o.getVersion();
            try {
                ProcessItem item = (ProcessItem) o.getProperty().getItem();
                ProcessorUtilities.generateCode(item, item.getProcess().getDefaultContext(), false, false);
                System.out.println("generated " + name);
            } catch (Throwable e) {
                failed++;
                System.out.println("failed " + name + ": " + e);
            }
        }
        System.out.println(jobs.size() + " jobs, " + failed + " failed");
        return IApplication.EXIT_OK;
    }

    @Override
    public void stop() {
    }
}
